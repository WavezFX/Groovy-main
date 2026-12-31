//! The Screen tab on Windows: DXGI Desktop Duplication for the picture, SendInput for the mouse
//! and keys, Groovy's fast typing path for text, the secure desktop told apart (UAC prompts and
//! the lock screen are never captured or typed into), the laptop's "being viewed" indicator with
//! its Stop, and the first-time OK for a new phone.
//!
//! Nothing here exists until a phone opens the Screen tab: the D3D device, the duplication and
//! the staging texture belong to one capture session and are freed when it ends.

use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource, DXGI_ERROR_ACCESS_DENIED, DXGI_ERROR_ACCESS_LOST,
    DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, UOI_NAME};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY, VK_A, VK_BACK, VK_C, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RETURN, VK_TAB, VK_V, VK_Z,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, SetCursorPos,
    SetWindowDisplayAffinity, ShowWindow, TranslateMessage, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_SYSTEMMODAL, MB_TOPMOST, MB_YESNO, MSG, SM_CXSCREEN, SW_SHOWNOACTIVATE,
    WDA_EXCLUDEFROMCAPTURE, WM_CLOSE, WM_DESTROY, WM_LBUTTONUP, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::server::{Blocked, Capture, Input, Screen, Watch};
use super::stream::Monitor;

/// Whether the input desktop is the user's own ("Default"), not Winlogon's (UAC, lock screen).
pub fn secure_desktop() -> bool {
    unsafe {
        let Ok(desk) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) else { return true };
        let mut name = [0u16; 64];
        let mut need = 0u32;
        let ok = GetUserObjectInformationW(windows::Win32::Foundation::HANDLE(desk.0), UOI_NAME, Some(name.as_mut_ptr().cast()), (name.len() * 2) as u32, Some(&mut need)).is_ok();
        let _ = CloseDesktop(desk);
        let n = String::from_utf16_lossy(&name);
        !ok || !n.trim_end_matches('\0').eq_ignore_ascii_case("Default")
    }
}

fn outputs() -> Vec<(IDXGIAdapter1, IDXGIOutput, Monitor)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if let Ok(d) = output.GetDesc() {
                    if d.AttachedToDesktop.as_bool() {
                        let r = d.DesktopCoordinates;
                        out.push((adapter.clone(), output, Monitor { left: r.left, top: r.top, width: (r.right - r.left).max(0) as u32, height: (r.bottom - r.top).max(0) as u32 }));
                    }
                }
                o += 1;
            }
            a += 1;
        }
    }
    // The primary monitor (at 0,0) first.
    out.sort_by_key(|(_, _, m)| (m.left != 0 || m.top != 0, m.left, m.top));
    out
}

struct Dup {
    ctx: ID3D11DeviceContext,
    device: ID3D11Device,
    dup: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
    held: bool,
}

// The D3D objects are used from the one capture thread only.
unsafe impl Send for Dup {}

impl Dup {
    fn open(monitor: usize) -> Result<Dup, Blocked> {
        if secure_desktop() {
            return Err(Blocked::Secure);
        }
        let all = outputs();
        let (adapter, output, _) = all.into_iter().nth(monitor).ok_or_else(|| Blocked::Other("That screen isn't connected any more.".into()))?;
        unsafe {
            let (mut device, mut ctx) = (None, None);
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx))
                .map_err(|e| Blocked::Other(format!("no graphics device: {e}")))?;
            let (device, ctx) = (device.ok_or(Blocked::Other("no graphics device".into()))?, ctx.ok_or(Blocked::Other("no graphics device".into()))?);
            let o1: IDXGIOutput1 = output.cast().map_err(|e| Blocked::Other(e.to_string()))?;
            let dup = o1.DuplicateOutput(&device).map_err(|e| if e.code() == DXGI_ERROR_ACCESS_DENIED || e.code().0 == 0x80070005u32 as i32 { Blocked::Secure } else { Blocked::Other(format!("Windows wouldn't share the screen: {e}")) })?;
            Ok(Dup { ctx, device, dup, staging: None, held: false })
        }
    }
}

impl Drop for Dup {
    fn drop(&mut self) {
        if self.held {
            unsafe {
                let _ = self.dup.ReleaseFrame();
            }
        }
    }
}

impl Capture for Dup {
    fn grab(&mut self, w: u32, h: u32, wait: Duration) -> Result<Option<Vec<u8>>, Blocked> {
        unsafe {
            if self.held {
                let _ = self.dup.ReleaseFrame();
                self.held = false;
            }
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res: Option<IDXGIResource> = None;
            if let Err(e) = self.dup.AcquireNextFrame(wait.as_millis() as u32, &mut info, &mut res) {
                if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                    return Ok(None);
                }
                // A desktop switch (UAC, lock), a mode change or a full-screen game: open again.
                if e.code() == DXGI_ERROR_ACCESS_LOST {
                    return Err(Blocked::Secure);
                }
                return Err(Blocked::Other(format!("capture failed: {e}")));
            }
            self.held = true;
            // Only the pointer moved: nothing new to send.
            if info.LastPresentTime == 0 && self.staging.is_some() {
                return Ok(None);
            }
            let Some(res) = res else { return Ok(None) };
            let tex: ID3D11Texture2D = res.cast().map_err(|e| Blocked::Other(e.to_string()))?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut desc);
            if self.staging.as_ref().is_none_or(|s| {
                let mut d = D3D11_TEXTURE2D_DESC::default();
                s.GetDesc(&mut d);
                d.Width != desc.Width || d.Height != desc.Height
            }) {
                let sd = D3D11_TEXTURE2D_DESC {
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                    MipLevels: 1,
                    ArraySize: 1,
                    ..desc
                };
                let mut t = None;
                self.device.CreateTexture2D(&sd, None, Some(&mut t)).map_err(|e| Blocked::Other(e.to_string()))?;
                self.staging = t;
            }
            let staging = self.staging.as_ref().ok_or(Blocked::Other("no staging texture".into()))?;
            self.ctx.CopyResource(staging, &tex);
            let _ = self.dup.ReleaseFrame();
            self.held = false;
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map)).map_err(|e| Blocked::Other(e.to_string()))?;
            let pixels = std::slice::from_raw_parts(map.pData as *const u8, map.RowPitch as usize * desc.Height as usize);
            let rgb = crate::screen::shrink::shrink_bgra(pixels, desc.Width, desc.Height, map.RowPitch as usize, w, h);
            self.ctx.Unmap(staging, 0);
            Ok(Some(rgb))
        }
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } } }
}

fn send(inputs: &[INPUT]) -> Result<(), Blocked> {
    let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if n as usize == inputs.len() {
        Ok(())
    } else {
        // Blocked by Windows: a window running as administrator, or the secure desktop.
        Err(Blocked::Other("Windows blocked that (an administrator window can't be controlled from the phone).".into()))
    }
}

fn chord(keys: &[VIRTUAL_KEY]) -> Vec<INPUT> {
    keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect()
}

fn point(x: i32, y: i32) -> Result<(), Blocked> {
    unsafe { SetCursorPos(x, y) }.map_err(|_| Blocked::Secure)
}

pub struct WinScreen;

impl Screen for WinScreen {
    fn monitors(&self) -> Vec<Monitor> {
        outputs().into_iter().map(|(_, _, m)| m).collect()
    }

    fn open(&self, monitor: usize) -> Result<Box<dyn Capture>, Blocked> {
        Ok(Box::new(Dup::open(monitor)?))
    }

    fn input(&self, ev: Input) -> Result<(), Blocked> {
        if secure_desktop() {
            return Err(Blocked::Secure);
        }
        match ev {
            Input::Click { x, y, right } => {
                point(x, y)?;
                let (d, u) = if right { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
                send(&[mouse(d, 0), mouse(u, 0)])
            }
            Input::Drag { x, y, phase } => {
                point(x, y)?;
                match phase {
                    0 => send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)]),
                    2 => send(&[mouse(MOUSEEVENTF_LEFTUP, 0)]),
                    _ => Ok(()),
                }
            }
            Input::Scroll { x, y, dx, dy } => {
                point(x, y)?;
                let mut v = Vec::new();
                if dy != 0 {
                    v.push(mouse(MOUSEEVENTF_WHEEL, dy));
                }
                if dx != 0 {
                    v.push(mouse(MOUSEEVENTF_HWHEEL, dx));
                }
                if v.is_empty() {
                    Ok(())
                } else {
                    send(&v)
                }
            }
            Input::Key(k) => {
                let keys: &[VIRTUAL_KEY] = match k {
                    "esc" => &[VK_ESCAPE],
                    "enter" => &[VK_RETURN],
                    "tab" => &[VK_TAB],
                    "backspace" => &[VK_BACK],
                    "copy" => &[VK_CONTROL, VK_C],
                    "paste" => &[VK_CONTROL, VK_V],
                    "undo" => &[VK_CONTROL, VK_Z],
                    "selectall" => &[VK_CONTROL, VK_A],
                    "alttab" => &[VK_MENU, VK_TAB],
                    "win" => &[VK_LWIN],
                    _ => return Ok(()),
                };
                send(&chord(keys))
            }
            // Groovy's fast typing path (what "type …" uses).
            Input::Text(s) => crate::pc::type_text(&s).map_err(Blocked::Other),
        }
    }

    fn encode(&self, bgr: &[u8], w: u32, h: u32, quality: f32) -> Result<Vec<u8>, String> {
        crate::screen::shrink::jpeg_bgr(bgr, w, h, quality)
    }
}

// ── The first-time OK ──────────────────────────────────────────────────────────────────────────

/// Asks on the laptop, on its own thread (a system-modal question that stays on top).
pub fn ask(name: &str, control: bool) -> bool {
    let text = if control {
        crate::i18n::tf("{name} wants to control this computer: click, scroll and type. Allow it? You can stop it any time from the bar at the top of the screen.", &[("name", name)])
    } else {
        crate::i18n::tf("{name} wants to see this computer's screen live. Allow it? A bar at the top shows while it watches.", &[("name", name)])
    };
    let title: Vec<u16> = "Groovy\0".encode_utf16().collect();
    let body: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { MessageBoxW(None, PCWSTR(body.as_ptr()), PCWSTR(title.as_ptr()), MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND | MB_SYSTEMMODAL) == IDYES }
}

// ── The "being viewed" bar ─────────────────────────────────────────────────────────────────────

struct Bar {
    hwnd: isize,
    controlling: bool,
}

fn bar() -> &'static Mutex<Option<Bar>> {
    static B: OnceLock<Mutex<Option<Bar>>> = OnceLock::new();
    B.get_or_init(|| Mutex::new(None))
}

fn on_stop() -> &'static Mutex<Option<Arc<dyn Fn() + Send + Sync>>> {
    static S: OnceLock<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

fn label() -> &'static Mutex<(String, bool)> {
    static L: OnceLock<Mutex<(String, bool)>> = OnceLock::new();
    L.get_or_init(|| Mutex::new((String::new(), false)))
}

const BAR_W: i32 = 460;
const BAR_H: i32 = 36;
const STOP_W: i32 = 84;

unsafe extern "system" fn bar_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let (text, controlling) = label().lock().unwrap().clone();
            // Amber while watched, red while controlled.
            let bg = CreateSolidBrush(windows::Win32::Foundation::COLORREF(if controlling { 0x002a2ad9 } else { 0x00128ae6 }));
            FillRect(dc, &RECT { left: 0, top: 0, right: BAR_W, bottom: BAR_H }, bg);
            let stop_bg = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00ffffff));
            FillRect(dc, &RECT { left: BAR_W - STOP_W - 6, top: 6, right: BAR_W - 6, bottom: BAR_H - 6 }, stop_bg);
            let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let font = CreateFontW(-15, 0, 0, 0, 600, 0, 0, 0, Default::default(), Default::default(), Default::default(), Default::default(), 0, PCWSTR(face.as_ptr()));
            let old = SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, windows::Win32::Foundation::COLORREF(0x00ffffff));
            let mut t: Vec<u16> = text.encode_utf16().collect();
            DrawTextW(dc, &mut t, &mut RECT { left: 12, top: 0, right: BAR_W - STOP_W - 12, bottom: BAR_H }, DT_SINGLELINE | DT_VCENTER);
            SetTextColor(dc, windows::Win32::Foundation::COLORREF(if controlling { 0x002a2ad9 } else { 0x00128ae6 }));
            let mut s: Vec<u16> = crate::i18n::t("Stop").encode_utf16().collect();
            DrawTextW(dc, &mut s, &mut RECT { left: BAR_W - STOP_W - 6, top: 6, right: BAR_W - 6, bottom: BAR_H - 6 }, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bg.into());
            let _ = DeleteObject(stop_bg.into());
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            // Anywhere on the bar stops it: one click, no menu.
            let f = on_stop().lock().unwrap().clone();
            if let Some(f) = f {
                std::thread::spawn(move || f());
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn bar_thread(ready: mpsc::Sender<isize>) {
    unsafe {
        let class: Vec<u16> = "GroovyPhoneViewing\0".encode_utf16().collect();
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { lpfnWndProc: Some(bar_proc), hInstance: inst.into(), lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() };
        RegisterClassW(&wc);
        let x = (GetSystemMetrics(SM_CXSCREEN) - BAR_W) / 2;
        let title: Vec<u16> = "Groovy\0".encode_utf16().collect();
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr()), WS_POPUP, x, 6, BAR_W, BAR_H, None, None, Some(inst.into()), None) else {
            let _ = ready.send(0);
            return;
        };
        let rgn = CreateRoundRectRgn(0, 0, BAR_W + 1, BAR_H + 1, BAR_H, BAR_H);
        SetWindowRgn(hwnd, Some(rgn), true);
        // Not in the picture the phone gets.
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = ready.send(hwnd.0 as isize);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Shows, updates or hides the bar. `stop` is what its click does.
pub fn indicate(who: Option<Watch>, stop: Arc<dyn Fn() + Send + Sync>) {
    *on_stop().lock().unwrap() = Some(stop);
    let mut b = bar().lock().unwrap();
    match who {
        None => {
            if let Some(old) = b.take() {
                unsafe {
                    let h = HWND(old.hwnd as *mut _);
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        Some(w) => {
            let (text, controlling) = match &w {
                Watch::Viewing(n) => (crate::i18n::tf("{name} is viewing this screen", &[("name", n)]), false),
                Watch::Controlling(n) => (crate::i18n::tf("{name} is controlling this computer", &[("name", n)]), true),
            };
            *label().lock().unwrap() = (format!("● {text}"), controlling);
            match b.as_mut() {
                Some(cur) => {
                    cur.controlling = controlling;
                    unsafe {
                        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(HWND(cur.hwnd as *mut _)), None, true);
                    }
                }
                None => {
                    let (tx, rx) = mpsc::channel();
                    let _ = std::thread::Builder::new().name("iphone-viewing-bar".into()).spawn(move || bar_thread(tx));
                    if let Ok(h) = rx.recv_timeout(Duration::from_secs(3)) {
                        if h != 0 {
                            *b = Some(Bar { hwnd: h, controlling });
                        }
                    }
                }
            }
        }
    }
}

