// The glass island (FIXES_ROUND3 item 2c, round 3B item 1).
//
// Windows blurs what is behind the island with the legacy "accent" blur
// (SetWindowCompositionAttribute, ACCENT_ENABLE_ACRYLICBLURBEHIND on Windows
// 11, the plain blur on Windows 10), behind a transparent webview. Unlike the
// DWM system backdrop (Tauri's Effect::Acrylic, DWMWA_SYSTEMBACKDROP_TYPE),
// which fills the whole window rectangle whatever the region (the owner's
// "grey square"), the accent blur stays inside the window region.
//
// The region (square top, rounded bottom corners, the CSS radius at the
// monitor's scale) is set in every style, Solid included, and again on every
// size change (set_island_rect, island::fit), so nothing outside the island is
// ever drawn. Where the accent can't be set, the page draws a CSS glass (a
// darker tint, no blur) on the transparent window: "css".
//
// Solid (the black island) when the user chose it, when Windows' own
// "Transparency effects" switch is off, or while battery saver is on: the
// watcher looks again every 30 seconds.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::island::WINDOW_LABEL;

/// What the island looks like: the black island, Windows' blur, or the page's own glass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Solid = 0,
    Blur = 1,
    Css = 2,
}

impl Look {
    pub fn as_str(self) -> &'static str {
        match self {
            Look::Solid => "solid",
            Look::Blur => "blur",
            Look::Css => "css",
        }
    }
    fn from_u8(v: u8) -> Look {
        match v {
            1 => Look::Blur,
            2 => Look::Css,
            _ => Look::Solid,
        }
    }
}

static LOOK: AtomicU8 = AtomicU8::new(0);
/// The island's last shape: window-logical x, y, width, height and the
/// bottom corners' radius.
static SHAPE: Mutex<(f64, f64, f64, f64, f64)> = Mutex::new((0.0, 0.0, 0.0, 0.0, 0.0));

/// Glass is drawn when it is chosen and Windows allows it right now.
pub fn wanted(style: &str, transparency: bool, battery_saver: bool) -> bool {
    style != "solid" && transparency && !battery_saver
}

/// The look for a wanted glass and whether Windows took the accent blur.
pub fn decide(glass: bool, accent_set: bool) -> Look {
    match (glass, accent_set) {
        (false, _) => Look::Solid,
        (true, true) => Look::Blur,
        (true, false) => Look::Css,
    }
}

/// The window region, in physical pixels: the island's rectangle with its
/// bottom corners rounded. A round rectangle that starts above the window
/// leaves the top corners square. None for an island with no size (hidden):
/// an empty region, nothing drawn.
pub fn region(shape: (f64, f64, f64, f64, f64), scale: f64) -> Option<(i32, i32, i32, i32, i32)> {
    let (x, y, w, h, r) = shape;
    if w < 1.0 || h < 1.0 || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let left = (x * scale).round() as i32;
    let right = ((x + w) * scale).round() as i32;
    let bottom = ((y + h) * scale).round() as i32;
    let radius = (r.clamp(0.0, h.min(w / 2.0)) * scale).round() as i32;
    Some((left, (y * scale).round() as i32 - 2 * radius, right + 1, bottom + 1, 2 * radius))
}

/// The pill's shape is the island (Settings → Island → Shape → Pill): its
/// region is its squircle, all four corners, where it floats.
/// The pill's corners' height (their width is SHAPE's radius); None for Classic.
static PILL: Mutex<Option<f64>> = Mutex::new(None);

/// The window region: Classic's round rectangle (left, top, right, bottom,
/// corner diameter), or the pill's squircle as a polygon. Physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Region {
    Round((i32, i32, i32, i32, i32)),
    Polygon(Vec<(i32, i32)>),
    /// Floating capsules (Backdrop: None): one squircle per capsule, joined.
    Parts(Vec<Vec<(i32, i32)>>),
}

/// One capsule of the open island: x, y, width, height, corner radius, in
/// CSS pixels from the island's top-left corner.
pub type Part = (f64, f64, f64, f64, f64);

/// The capsules the page last measured (Backdrop: None, capsules Dec 2026),
/// with the island's width and height they were measured at. Only used while
/// the island is still that size: a moving island is drawn whole, and the
/// page sends its capsules again once it settles.
static PARTS: Mutex<(f64, f64, Vec<Part>)> = Mutex::new((0.0, 0.0, Vec::new()));

/// The most capsules the region takes (the page sends far fewer).
pub const MAX_PARTS: usize = 48;

/// The page's capsules for the island `w`×`h` (empty: the whole island).
pub fn parts(app: &AppHandle, w: f64, h: f64, parts: Vec<Part>) {
    let parts: Vec<Part> = parts.into_iter().filter(|p| [p.0, p.1, p.2, p.3, p.4].iter().all(|v| v.is_finite()) && p.2 >= 1.0 && p.3 >= 1.0).take(MAX_PARTS).collect();
    {
        let mut cur = PARTS.lock().unwrap();
        if cur.0 == w && cur.1 == h && cur.2 == parts {
            return;
        }
        *cur = (w, h, parts);
    }
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        reshape(&win);
    }
}

/// The capsules' region, in physical pixels: each capsule's squircle at the
/// island's place (`x`, `y`), cut to the island. None when the capsules were
/// measured at another size (`w`×`h` now) or there are none.
pub fn parts_region(island: (f64, f64, f64, f64), measured: (f64, f64), parts: &[Part], scale: f64) -> Option<Vec<Vec<(i32, i32)>>> {
    let (x, y, w, h) = island;
    if parts.is_empty() || !scale.is_finite() || scale <= 0.0 || (measured.0 - w).abs() > 1.0 || (measured.1 - h).abs() > 1.0 {
        return None;
    }
    let mut out = Vec::with_capacity(parts.len());
    for &(px, py, pw, ph, r) in parts {
        // Cut to the island: nothing outside it is ever drawn.
        let (l, t) = (px.max(0.0), py.max(0.0));
        let (rr, b) = ((px + pw).min(w), (py + ph).min(h));
        if rr - l < 1.0 || b - t < 1.0 {
            continue;
        }
        let r = r.clamp(0.0, ((rr - l) / 2.0).min((b - t) / 2.0));
        let steps = ((r * scale).ceil() as usize).clamp(4, 32);
        let pts = crate::squircle::points((x + l) * scale, (y + t) * scale, (rr - l) * scale, (b - t) * scale, r * scale, r * scale, steps);
        let mut poly: Vec<(i32, i32)> = Vec::with_capacity(pts.len());
        for (qx, qy) in pts {
            let q = (qx.round() as i32, qy.round() as i32);
            if poly.last() != Some(&q) {
                poly.push(q);
            }
        }
        if poly.len() >= 3 {
            out.push(poly);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The pill's region, in physical pixels: its squircle (squircle.rs, the
/// curve the page draws) at the island's place, with enough points per
/// corner that no step is over about two pixels at this scale. None for an
/// island with no size.
pub fn pill_region(shape: (f64, f64, f64, f64, f64), ry: f64, scale: f64) -> Option<Vec<(i32, i32)>> {
    let (x, y, w, h, rx) = shape;
    if w < 1.0 || h < 1.0 || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let (dx, dy) = crate::squircle::radii(w, h, rx, ry);
    let rad = dx.max(dy) * scale;
    let steps = (rad.ceil() as usize).clamp(8, 48);
    let pts = crate::squircle::points(x * scale, y * scale, w * scale, h * scale, rx * scale, ry * scale, steps);
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(pts.len());
    for (px, py) in pts {
        let p = (px.round() as i32, py.round() as i32);
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    Some(out)
}

/// The left edge of an island `w` wide centred in a window `window_w` wide.
pub fn centred_left(window_w: f64, w: f64) -> f64 {
    ((window_w - w) / 2.0).max(0.0)
}

/// The left edge of an island `w` wide in a window `window_w` wide, at the
/// side a moved pill grows from (centred, at the left, at the right).
pub fn anchored_left(side: crate::pill_place::Side, window_w: f64, w: f64) -> f64 {
    match side {
        crate::pill_place::Side::Centre => centred_left(window_w, w),
        crate::pill_place::Side::Left => 0.0,
        crate::pill_place::Side::Right => (window_w - w).max(0.0),
    }
}

pub fn look() -> Look {
    Look::from_u8(LOOK.load(Ordering::Relaxed))
}

/// Windows' battery saver is on (the minis keep still then too).
pub fn battery_saver() -> bool {
    os::battery_saver_on()
}

/// Windows' blur behind a raw window of Groovy's own (the native pill): on
/// when Windows' transparency effects are on, battery saver is off and the
/// island isn't Solid. False when it is off or Windows didn't take it.
/// Not once the blur was seen filling a window's corners this run (then each
/// native window draws its own glass and its corners stay see-through).
#[cfg(windows)]
pub fn native_blur(hwnd: isize, style: &str) -> bool {
    let on = wanted(style, os::transparency_on(), os::battery_saver_on()) && !BLUR_LEAKS.load(Ordering::Relaxed);
    let took = os::set_accent_hwnd(windows::Win32::Foundation::HWND(hwnd as *mut _), on);
    if on && took {
        check_native_corners(hwnd);
    }
    on && took
}

/// The native windows' corners checked once a run, as the web island's are
/// (check_blur_later): the first blurred native window's top-left corner pixel
/// (inside its rectangle, outside its region) is read off the screen; if it is
/// the accent's flat tint while the desktop beside it isn't, the accent goes
/// off for a moment to confirm, then stays off, BLUR_LEAKS is set (the web
/// island and every later native window keep their own glass) and the window
/// is told (`NATIVE_GLASS_OFF`) to draw again without the blur. One short-lived
/// thread, once a run; no timer.
#[cfg(windows)]
fn check_native_corners(hwnd: isize) {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ONCE.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("groovy-native-glass".into()).spawn(move || {
        let h = windows::Win32::Foundation::HWND(hwnd as *mut _);
        // A few looks over the first seconds: the window may still be hidden or covered.
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(400));
            let Some((corner, beside)) = os::hwnd_corner_pixels(h) else { continue };
            if beside.is_empty() {
                continue;
            }
            if !blur_leaks(corner, &beside) {
                return;
            }
            os::set_accent_hwnd(h, false);
            let mut gone = false;
            for _ in 0..6 {
                std::thread::sleep(Duration::from_millis(150));
                if os::hwnd_corner_pixels(h).is_some_and(|(c, _)| !blur_leaks(c, &beside)) {
                    gone = true;
                    break;
                }
            }
            if gone {
                BLUR_LEAKS.store(true, Ordering::Relaxed);
                crate::log::line(format!("native glass: the blur filled the corners (rgb{corner:?}); own glass this run"));
                os::post(h, NATIVE_GLASS_OFF);
            } else {
                os::set_accent_hwnd(h, true);
                crate::log::line("native glass: the corner looked like the tint but was what is behind; blur kept");
            }
            return;
        }
    });
}

/// Posted to a native window whose blur filled its corners: draw again without it.
#[cfg(windows)]
pub const NATIVE_GLASS_OFF: u32 = 0x8000 + 0x47; // WM_APP + 0x47

/// Turns the blur on or off as the settings and Windows say, and tells the
/// island page (which then draws a light tint, or its own glass, instead of black).
pub fn apply(app: &AppHandle) {
    let (style, strength) = app
        .try_state::<crate::Shared>()
        .map(|s| {
            let s = s.settings.lock().unwrap();
            (s.island_style.clone(), s.glass_strength.clone())
        })
        .unwrap_or_else(|| ("glass".into(), "balanced".into()));
    let glass = cfg!(windows) && wanted(&style, os::transparency_on(), os::battery_saver_on());
    let Some(win) = app.get_webview_window(WINDOW_LABEL) else { return };
    let before = look();
    // Clear asks Windows for its plain blur, the others for acrylic (looks and
    // layout, 2 Dec 2026): a change of strength on a blurred island sets the
    // accent again, once, here; nothing runs while it stays the same.
    let light = plain_blur(&strength);
    if LIGHT.swap(light, Ordering::Relaxed) != light && glass && before == Look::Blur {
        os::set_accent(&win, true);
    }
    let now = match (glass, before) {
        // Already blurred (or on the page's glass): nothing to ask Windows again.
        (true, Look::Blur | Look::Css) => before,
        // The accent blur if it stays in the shape; else the page's tint,
        // opaque enough to read.
        (true, Look::Solid) => decide(true, !BLUR_LEAKS.load(Ordering::Relaxed) && os::set_accent(&win, true)),
        (false, _) => {
            if before == Look::Blur {
                os::set_accent(&win, false);
            }
            Look::Solid
        }
    };
    LOOK.store(now as u8, Ordering::Relaxed);
    reshape(&win);
    if now != before {
        crate::log::line(format!("island style: {}", now.as_str()));
        let _ = app.emit_to(WINDOW_LABEL, "island-glass", now.as_str());
        if now == Look::Blur {
            check_blur_later(app.clone());
        }
    }
}

/// Some Windows builds and sessions (CI's runner among them) draw the accent
/// "blur" as a flat, opaque tint over the whole window rectangle, whatever the
/// region: the grey square again, and nothing shows through. Shortly after the
/// blur goes on, one pixel just outside the island's rounded corner is read
/// from the screen: if it is the tint while the desktop beside the window is
/// not, the blur is turned off for this run and the page draws its own glass
/// (round 3B items 1 and 1b).
fn check_blur_later(app: AppHandle) {
    let _ = std::thread::Builder::new().name("groovy-glass-check".into()).spawn(move || {
        // Read once the island is open (folded away, its window is a thin strip),
        // then keep looking for the first minute: the tint can only be told
        // apart from what is behind the island once that differs from it (a
        // dark window behind, then the desktop), so a single early reading
        // missed it (builds of fee1ba8 and e1da2d1).
        let mut opened = None;
        // A dark window behind the corner is ruled out at most four times: the
        // blur is never flickered off and on every second.
        let mut tries = 4;
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(1000));
            if look() != Look::Blur {
                return;
            }
            let Some(win) = app.get_webview_window(WINDOW_LABEL) else { return };
            let Some((corner, beside)) = os::corner_pixels(&win) else { continue };
            let since = *opened.get_or_insert_with(std::time::Instant::now);
            if tries > 0 && blur_leaks(corner, &beside) && {
                tries -= 1;
                let ours = confirm_leak(&win, &beside);
                if !ours {
                    crate::log::line(format!("glass check: the corner looks like the tint (rgb{corner:?}) but is what is behind; blur kept"));
                }
                ours
            } {
                os::set_accent(&win, false);
                BLUR_LEAKS.store(true, Ordering::Relaxed);
                LOOK.store(Look::Css as u8, Ordering::Relaxed);
                reshape(&win);
                crate::log::line(format!("island style: css (the blur filled the corners: rgb{corner:?})"));
                let _ = app.emit_to(WINDOW_LABEL, "island-glass", Look::Css.as_str());
                return;
            }
            if since.elapsed() >= WATCH_CORNERS {
                return;
            }
        }
    });
}

/// How long after the island opens its corners are still checked.
const WATCH_CORNERS: Duration = Duration::from_secs(60);

/// Something dark behind the corner (a dark browser tab) looks like the tint:
/// the blur is turned off for a moment, and only if the corner then changes
/// was it the blur (round 3C item 1: a false alarm here left the owner with
/// clear glass). Windows can take more than a frame to repaint without the
/// accent, so the corner is read a few times before deciding. The accent is
/// left off when the leak is confirmed, back on otherwise.
fn confirm_leak(win: &tauri::WebviewWindow, beside: &[(u8, u8, u8)]) -> bool {
    os::set_accent(win, false);
    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(200));
        if os::corner_pixels(win).is_some_and(|(c, _)| !blur_leaks(c, beside)) {
            return true;
        }
    }
    os::set_accent(win, true);
    false
}

/// Clear is on: the accent is Windows' plain blur instead of acrylic.
static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Which blur a glass strength asks Windows for: Clear the plain blur (lighter,
/// no acrylic noise or milky luminosity), Balanced and Frosted acrylic, which
/// the page then tints (core/glass.ts). Windows 10 has only the plain blur.
pub fn plain_blur(strength: &str) -> bool {
    strength == "clear"
}

/// Set once the accent blur was seen filling the corners: this run keeps the page's glass.
static BLUR_LEAKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The accent's tint, as it shows when Windows draws it flat.
const TINT_RGB: (u8, u8, u8) = (0x12, 0x14, 0x18);

/// The pixel outside the rounded corner is the flat tint while the desktop
/// next to the window isn't: the blur is drawn outside the island.
pub fn blur_leaks(corner: (u8, u8, u8), beside: &[(u8, u8, u8)]) -> bool {
    let near = |a: (u8, u8, u8), b: (u8, u8, u8)| a.0.abs_diff(b.0) <= 6 && a.1.abs_diff(b.1) <= 6 && a.2.abs_diff(b.2) <= 6;
    near(corner, TINT_RGB) && !beside.is_empty() && beside.iter().all(|&b| !near(b, TINT_RGB))
}

/// The island moved or changed size: the region follows it, in this same call.
pub fn shape(app: &AppHandle, x: f64, y: f64, w: f64, h: f64, radius: f64, pill: Option<f64>) {
    *SHAPE.lock().unwrap() = (x, y, w, h, radius);
    *PILL.lock().unwrap() = pill;
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        reshape(&win);
    }
}

/// The window was resized: the region is centred on it again.
pub fn refit(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        reshape(&win);
    }
}

fn reshape(win: &tauri::WebviewWindow) {
    let scale = win.scale_factor().unwrap_or(1.0);
    let mut shape = *SHAPE.lock().unwrap();
    if shape.2 < 1.0 {
        // Nothing measured yet: leave the window as it is.
        return;
    }
    // The island sits at the top centre of the window, whose size follows
    // it (island::fit): centre it on the window as it is now, not as the
    // page last measured it. A moved pill grows from one side or upward
    // (island::anchor, pill move): the region sits at that side, as the page draws it.
    if let Ok(size) = win.inner_size() {
        let (ww, wh) = (size.width as f64 / scale, size.height as f64 / scale);
        let a = crate::island::anchor();
        shape.0 = anchored_left(a.h, ww, shape.2);
        if a.v == crate::pill_place::Edge::Bottom {
            shape.1 = (wh - shape.3).max(0.0);
        }
    }
    let pill = *PILL.lock().unwrap();
    // Backdrop None: the window is only the capsules (one region, their
    // union), so Windows' blur sits behind them alone and the desktop between
    // them is no part of the window, whatever the glass (the page's own glass
    // and Solid draw nothing there either).
    let capsules = {
        let p = PARTS.lock().unwrap();
        parts_region((shape.0, shape.1, shape.2, shape.3), (p.0, p.1), &p.2, scale)
    };
    let r = match (capsules, pill) {
        (Some(parts), _) => Some(Region::Parts(parts)),
        (None, Some(ry)) => pill_region(shape, ry, scale).map(Region::Polygon),
        (None, None) => region(shape, scale).map(Region::Round),
    };
    os::set_region(win, r);
    // Windows works out where the accent blur goes when it is set: set after
    // a new region, or it keeps filling the old one (CI's corner test saw the
    // tint in the corners, round 3B item 1).
    if look() == Look::Blur {
        os::set_accent(win, true);
    }
}

/// How often the backdrop's brightness is looked at, at most (round 3B item 1b).
const SAMPLE_EVERY: Duration = Duration::from_secs(60);

/// How much a bright backdrop raises the glass tint, 0–1, in steps of 0.05:
/// nothing up to a mid-bright backdrop, all of it on a white one.
pub fn boost_for(luminance: f64) -> f64 {
    if !luminance.is_finite() {
        return 0.0;
    }
    let b = ((luminance - 0.6) / 0.35).clamp(0.0, 1.0);
    (b * 20.0).round() / 20.0
}

/// The average brightness (0–1) of sampled pixels; None with nothing sampled.
pub fn luminance(pixels: &[(u8, u8, u8)]) -> Option<f64> {
    if pixels.is_empty() {
        return None;
    }
    let sum: f64 = pixels.iter().map(|&(r, g, b)| 0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64).sum();
    Some(sum / pixels.len() as f64 / 255.0)
}

/// Looks again every 30 seconds (a job on the scheduler): transparency
/// switched off, battery saver on. While the island is glass, the backdrop's
/// brightness is sampled once a minute, or as soon as the wallpaper changes,
/// and the page raises its tint only as far as a bright backdrop needs (round
/// 3B item 1b).
pub fn spawn_watch(app: AppHandle) {
    apply(&app);
    if cfg!(windows) {
        crate::scheduler::add("glass", Duration::from_secs(2), |_| crate::scheduler::Next::Every(WATCH_EVERY), watch);
    }
}

const WATCH_EVERY: Duration = Duration::from_secs(30);

/// When the backdrop was last sampled, the wallpaper then, and the tint boost.
static SAMPLED: Mutex<(Option<std::time::Instant>, String, f64)> = Mutex::new((None, String::new(), 0.0));

fn watch(app: &AppHandle) {
    apply(app);
    if look() == Look::Solid {
        return;
    }
    let mut guard = SAMPLED.lock().unwrap();
    let (sampled, wallpaper, boost) = &mut *guard;
    let now_wallpaper = os::wallpaper();
    if sampled.is_some_and(|at| at.elapsed() < SAMPLE_EVERY) && now_wallpaper == *wallpaper {
        return;
    }
    *wallpaper = now_wallpaper;
    *sampled = Some(std::time::Instant::now());
    let pixels = app.get_webview_window(WINDOW_LABEL).map(|w| os::backdrop(&w)).unwrap_or_default();
    let next = luminance(&pixels).map(boost_for).unwrap_or(*boost);
    if (next - *boost).abs() >= 0.05 {
        *boost = next;
        crate::log::line(format!("glass tint boost: {next:.2}"));
        let _ = app.emit_to(WINDOW_LABEL, "island-glass-boost", next);
    }
}

/// "solid", "blur" or "css" (the page's own glass).
#[tauri::command]
pub fn island_glass() -> &'static str {
    look().as_str()
}

#[cfg(windows)]
mod os {
    use tauri::WebviewWindow;
    use windows::core::{s, w, BOOL};
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{CreatePolyPolygonRgn, CreatePolygonRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetDC, GetPixel, GetSysColor, ReleaseDC, SetWindowRgn, COLOR_DESKTOP, HGDIOBJ, WINDING};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};

    fn hwnd(win: &WebviewWindow) -> Option<HWND> {
        let raw = win.hwnd().ok()?.0 as isize;
        (raw != 0).then(|| HWND(raw as *mut _))
    }

    fn dword(key: windows::Win32::System::Registry::HKEY, path: windows::core::PCWSTR, name: windows::core::PCWSTR) -> Option<u32> {
        let mut value = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let r = unsafe { RegGetValueW(key, path, name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut u32 as *mut _), Some(&mut size)) };
        r.is_ok().then_some(value)
    }

    /// Settings → Personalisation → Colours → Transparency effects (on when unset).
    pub fn transparency_on() -> bool {
        dword(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("EnableTransparency")) != Some(0)
    }

    pub fn battery_saver_on() -> bool {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s).is_ok() && s.SystemStatusFlag == 1 }
    }

    /// Windows 11 is build 22000 and later.
    fn windows_11() -> bool {
        let mut buf = [0u16; 16];
        let mut size = (buf.len() * 2) as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut size),
            )
        };
        if r.is_err() {
            return false;
        }
        let text = String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1).min(buf.len())]);
        text.trim().parse::<u32>().is_ok_and(|b| b >= 22000)
    }

    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        /// AABBGGRR: the tint the blur is mixed with.
        gradient: u32,
        animation: u32,
    }

    #[repr(C)]
    struct CompositionData {
        attribute: u32,
        data: *mut core::ffi::c_void,
        size: usize,
    }

    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
    /// The page's own tint (rgba(18,20,24,…), core/glass.ts) does the rest:
    /// barely any here, so the blurred desktop shows through (round 3B item 1b).
    const TINT: u32 = 0x10_18_14_12;

    type SetWca = unsafe extern "system" fn(HWND, *mut CompositionData) -> BOOL;

    /// The accent blur on or off. False when Windows didn't take it (then the page draws its own glass).
    pub fn set_accent(win: &WebviewWindow, on: bool) -> bool {
        let Some(hwnd) = hwnd(win) else { return false };
        set_accent_hwnd(hwnd, on)
    }

    /// `set_accent` for any window of Groovy's own (the native pill, win.rs).
    pub fn set_accent_hwnd(hwnd: HWND, on: bool) -> bool {
        unsafe {
            let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else { return false };
            let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else { return false };
            let set: SetWca = std::mem::transmute(proc);
            let light = super::LIGHT.load(std::sync::atomic::Ordering::Relaxed);
            let state = match (on, windows_11() && !light) {
                (false, _) => ACCENT_DISABLED,
                (true, true) => ACCENT_ENABLE_ACRYLICBLURBEHIND,
                (true, false) => ACCENT_ENABLE_BLURBEHIND,
            };
            let mut policy = AccentPolicy { state, flags: 2, gradient: TINT, animation: 0 };
            let mut data = CompositionData {
                attribute: WCA_ACCENT_POLICY,
                data: &mut policy as *mut AccentPolicy as *mut _,
                size: std::mem::size_of::<AccentPolicy>(),
            };
            let took = set(hwnd, &mut data).as_bool();
            // A new accent can bring the frame back: no border in the accent colour.
            crate::platform::no_frame_border_hwnd(hwnd.0 as isize);
            took
        }
    }

    /// The wallpaper's file and the desktop colour: a change means sample again.
    pub fn wallpaper() -> String {
        let mut buf = [0u16; 520];
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
        }
        .is_ok();
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = if ok { String::from_utf16_lossy(&buf[..end]) } else { String::new() };
        format!("{path}|{}", unsafe { GetSysColor(COLOR_DESKTOP) })
    }

    /// A native window's top-left pixel on the screen (inside its rectangle,
    /// outside its rounded region) and the screen beside it, left and right.
    pub fn hwnd_corner_pixels(hwnd: HWND) -> Option<((u8, u8, u8), Vec<(u8, u8, u8)>)> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
        if r.right - r.left < 24 || r.bottom - r.top < 16 || !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd) }.as_bool() {
            return None;
        }
        unsafe {
            let dc = GetDC(None);
            if dc.is_invalid() {
                return None;
            }
            let read = |x: i32, y: i32| {
                let c = GetPixel(dc, x, y).0;
                (c != 0xFFFF_FFFF).then(|| ((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8))
            };
            let corner = read(r.left + 1, r.top + 1);
            let beside: Vec<_> = [(r.left - 4, r.top + 1), (r.right + 3, r.top + 1)].into_iter().filter_map(|(x, y)| read(x, y)).collect();
            ReleaseDC(None, dc);
            Some((corner?, beside))
        }
    }

    pub fn post(hwnd: HWND, msg: u32) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(hwnd), msg, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(0));
        }
    }

    /// The screen just outside the island's bottom-left rounded corner (inside
    /// the window, outside the region), and beside the window there.
    pub fn corner_pixels(win: &WebviewWindow) -> Option<((u8, u8, u8), Vec<(u8, u8, u8)>)> {
        let hwnd = hwnd(win)?;
        let mut r = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
        if r.right - r.left < 120 || r.bottom - r.top < 60 {
            return None;
        }
        unsafe {
            let dc = GetDC(None);
            if dc.is_invalid() {
                return None;
            }
            let read = |x: i32, y: i32| {
                let c = GetPixel(dc, x, y).0;
                (c != 0xFFFF_FFFF).then(|| ((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8))
            };
            let corner = read(r.left + 1, r.bottom - 2);
            let beside: Vec<_> = [(r.left - 4, r.bottom - 2), (r.left + 1, r.bottom + 4), (r.right + 3, r.bottom - 2)]
                .into_iter()
                .filter_map(|(x, y)| read(x, y))
                .collect();
            ReleaseDC(None, dc);
            Some((corner?, beside))
        }
    }

    /// Pixels just around the island window: what shows through its glass.
    /// Twelve GetPixel calls, once a minute at most.
    pub fn backdrop(win: &WebviewWindow) -> Vec<(u8, u8, u8)> {
        let Some(hwnd) = hwnd(win) else { return Vec::new() };
        let mut r = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() || r.right <= r.left {
            return Vec::new();
        }
        let mut points: Vec<(i32, i32)> = (0..8).map(|i| (r.left + (r.right - r.left) * (2 * i + 1) / 16, r.bottom + 16)).collect();
        let mid = r.top + (r.bottom - r.top) / 2;
        points.extend([(r.left - 16, mid), (r.right + 16, mid), (r.left - 16, r.bottom), (r.right + 16, r.bottom)]);
        unsafe {
            let dc = GetDC(None);
            if dc.is_invalid() {
                return Vec::new();
            }
            let pixels = points
                .into_iter()
                .map(|(x, y)| GetPixel(dc, x, y).0)
                .filter(|&c| c != 0xFFFF_FFFF)
                .map(|c| ((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8))
                .collect();
            ReleaseDC(None, dc);
            pixels
        }
    }

    pub fn set_region(win: &WebviewWindow, region: Option<super::Region>) {
        let Some(hwnd) = hwnd(win) else { return };
        unsafe {
            let rgn = match region {
                Some(super::Region::Round((l, t, r, b, d))) => CreateRoundRectRgn(l, t, r, b, d, d),
                // The pill's squircle: Windows draws, blurs and hit-tests only inside it.
                Some(super::Region::Polygon(pts)) if pts.len() >= 3 => {
                    let pts: Vec<POINT> = pts.into_iter().map(|(x, y)| POINT { x, y }).collect();
                    CreatePolygonRgn(&pts, WINDING)
                }
                // The capsules: overlapping squircles in one region (WINDING joins them).
                Some(super::Region::Parts(polys)) if !polys.is_empty() => {
                    let counts: Vec<i32> = polys.iter().map(|p| p.len() as i32).collect();
                    let pts: Vec<POINT> = polys.into_iter().flatten().map(|(x, y)| POINT { x, y }).collect();
                    CreatePolyPolygonRgn(pts.as_ptr(), &counts, WINDING)
                }
                Some(super::Region::Polygon(_)) | Some(super::Region::Parts(_)) | None => CreateRectRgn(0, 0, 0, 0),
            };
            if rgn.is_invalid() {
                return;
            }
            // Windows owns the region once it is set; only a refused one is ours to free.
            if SetWindowRgn(hwnd, Some(rgn), true) == 0 {
                let _ = DeleteObject(HGDIOBJ(rgn.0));
            }
        }
    }
}

#[cfg(not(windows))]
mod os {
    use tauri::WebviewWindow;
    pub fn transparency_on() -> bool {
        false
    }
    pub fn battery_saver_on() -> bool {
        false
    }
    pub fn set_accent(_win: &WebviewWindow, _on: bool) -> bool {
        false
    }
    pub fn set_region(_win: &WebviewWindow, _region: Option<super::Region>) {}
    pub fn wallpaper() -> String {
        String::new()
    }
    pub fn backdrop(_win: &WebviewWindow) -> Vec<(u8, u8, u8)> {
        Vec::new()
    }
    pub fn corner_pixels(_win: &WebviewWindow) -> Option<((u8, u8, u8), Vec<(u8, u8, u8)>)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_that_fills_the_corners_is_caught() {
        let tint = (0x12, 0x14, 0x18);
        assert!(blur_leaks(tint, &[(255, 0, 255), (255, 0, 255)]));
        assert!(blur_leaks((0x14, 0x15, 0x1a), &[(40, 120, 200)]));
        // The desktop shows in the corner: fine.
        assert!(!blur_leaks((255, 0, 255), &[(255, 0, 255)]));
        // A dark wallpaper the colour of the tint: can't tell, keep the blur.
        assert!(!blur_leaks(tint, &[tint]));
        assert!(!blur_leaks(tint, &[]));
    }

    #[test]
    fn only_clear_asks_for_the_plain_blur() {
        assert!(plain_blur("clear"));
        assert!(!plain_blur("balanced"));
        assert!(!plain_blur("frosted"));
        assert!(!plain_blur(""));
    }

    #[test]
    fn only_a_bright_backdrop_raises_the_tint() {
        assert_eq!(boost_for(0.0), 0.0);
        assert_eq!(boost_for(0.5), 0.0);
        assert_eq!(boost_for(1.0), 1.0);
        let mid = boost_for(0.78);
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert_eq!(boost_for(f64::NAN), 0.0);
        assert_eq!(luminance(&[]), None);
        assert!((luminance(&[(255, 255, 255)]).unwrap() - 1.0).abs() < 1e-9);
        let magenta = luminance(&[(255, 0, 255)]).unwrap();
        assert!(magenta < 0.3, "{magenta}");
    }

    #[test]
    fn glass_needs_the_choice_windows_transparency_and_no_battery_saver() {
        assert!(wanted("glass", true, false));
        assert!(!wanted("solid", true, false));
        assert!(!wanted("glass", false, false));
        assert!(!wanted("glass", true, true));
        // An unknown value (a newer version's) is glass, the default.
        assert!(wanted("frosted", true, false));
    }

    #[test]
    fn the_region_is_the_island_with_its_bottom_corners_rounded() {
        // A 640×200 island centred in the 720 panel, radius 22, at 150 %.
        let r = region((40.0, 0.0, 640.0, 200.0, 22.0), 1.5).unwrap();
        assert_eq!(r, (60, -66, 1021, 301, 66));
        // Top corners: the round rectangle starts a whole radius above the window.
        assert!(r.1 + r.4 / 2 <= 0);
    }

    #[test]
    fn the_blur_if_windows_takes_it_else_the_pages_own_glass() {
        assert_eq!(decide(false, false), Look::Solid);
        assert_eq!(decide(false, true), Look::Solid);
        assert_eq!(decide(true, true), Look::Blur);
        assert_eq!(decide(true, false), Look::Css);
        assert_eq!(Look::Css.as_str(), "css");
    }

    #[test]
    fn no_system_backdrop_is_ever_asked_for() {
        // Effect::Acrylic/Mica are the DWM system backdrop: it fills the whole
        // window rectangle, whatever the region (round 3B item 1).
        let src = include_str!("glass.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        for banned in ["Effect::Acrylic", "Effect::Mica", "set_effects(", "DWMWA_SYSTEMBACKDROP_TYPE"] {
            assert!(!code.lines().any(|l| l.contains(banned) && !l.trim_start().starts_with("//")), "{banned}");
        }
    }

    #[test]
    fn the_capsules_region_is_one_squircle_per_capsule_inside_the_island() {
        let parts = [(170.0, 8.0, 300.0, 32.0, 16.0), (10.0, 300.0, 620.0, 44.0, 22.0), (600.0, 100.0, 80.0, 40.0, 12.0)];
        let polys = parts_region((40.0, 6.0, 640.0, 360.0), (640.0, 360.0), &parts, 1.5).unwrap();
        assert_eq!(polys.len(), 3);
        for p in &polys {
            assert!(p.len() >= 8);
            for &(x, y) in p {
                // Inside the island (at 1.5×: 60..1020 across, 9..549 down), the third capsule cut at its right edge.
                assert!((60..=1020).contains(&x) && (9..=549).contains(&y), "{x},{y}");
            }
        }
        // The top bar's capsule spans 170..470 at x 40: 315..765 physical.
        let xs: Vec<i32> = polys[0].iter().map(|p| p.0).collect();
        assert_eq!((*xs.iter().min().unwrap(), *xs.iter().max().unwrap()), (315, 765));
        // Measured for another size (the island is moving): the whole island instead.
        assert_eq!(parts_region((40.0, 6.0, 500.0, 200.0), (640.0, 360.0), &parts, 1.5), None);
        assert_eq!(parts_region((40.0, 6.0, 640.0, 360.0), (640.0, 360.0), &[], 1.5), None);
        // A capsule wholly outside the island is dropped.
        assert_eq!(parts_region((0.0, 0.0, 640.0, 360.0), (640.0, 360.0), &[(700.0, 0.0, 40.0, 40.0, 8.0)], 1.0), None);
    }

    #[test]
    fn a_hidden_island_has_an_empty_region() {
        assert_eq!(region((268.0, 0.0, 184.0, 0.0, 14.0), 1.0), None);
        assert_eq!(region((0.0, 0.0, 0.0, 30.0, 14.0), 1.0), None);
        assert_eq!(region((0.0, 0.0, 100.0, 30.0, 14.0), f64::NAN), None);
    }

    #[test]
    fn a_moved_pill_sits_at_the_side_it_grows_from() {
        use crate::pill_place::Side;
        assert_eq!(anchored_left(Side::Centre, 700.0, 62.0), 319.0);
        assert_eq!(anchored_left(Side::Left, 700.0, 62.0), 0.0);
        assert_eq!(anchored_left(Side::Right, 700.0, 62.0), 638.0);
        assert_eq!(anchored_left(Side::Right, 50.0, 62.0), 0.0);
    }

    #[test]
    fn the_island_is_centred_on_the_window_it_is_in() {
        assert_eq!(centred_left(720.0, 640.0), 40.0);
        assert_eq!(centred_left(640.0, 640.0), 0.0);
        // A window not grown yet never puts the island left of its edge.
        assert_eq!(centred_left(184.0, 640.0), 0.0);
    }

    #[test]
    fn the_pill_region_is_its_squircle_where_it_floats_at_every_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for (w, h, r, ry) in [(62.0, 34.0, 28.0, 17.0), (112.0, 34.0, 28.0, 17.0), (640.0, 236.0, 32.0, 32.0), (700.0, 300.0, 32.0, 32.0), (400.0, 90.0, 32.0, 32.0)] {
                let x = centred_left(w + 20.0, w);
                let pts = pill_region((x, 6.0, w, h, r), ry, scale).unwrap();
                let (min_x, max_x) = (pts.iter().map(|p| p.0).min().unwrap(), pts.iter().map(|p| p.0).max().unwrap());
                let (min_y, max_y) = (pts.iter().map(|p| p.1).min().unwrap(), pts.iter().map(|p| p.1).max().unwrap());
                assert_eq!(min_y, (6.0 * scale).round() as i32, "floats under the top edge ({scale})");
                assert_eq!(max_y, ((6.0 + h) * scale).round() as i32);
                assert_eq!(max_x - min_x, ((x + w) * scale).round() as i32 - (x * scale).round() as i32);
                // No square corner: the box's corner pixel isn't on the outline,
                // and every corner point lies on the curve to within a pixel.
                assert!(!pts.contains(&(min_x, min_y)));
                for &(px, py) in &pts {
                    let d = crate::squircle::distance(px as f64, py as f64, x * scale, 6.0 * scale, w * scale, h * scale, r * scale, ry * scale);
                    assert!(d.abs() <= 0.75, "{px},{py} off the curve by {d} at {scale}");
                }
                // Steps of about two pixels at most along each corner.
                for p in pts.windows(2) {
                    let (dx, dy) = ((p[1].0 - p[0].0) as f64, (p[1].1 - p[0].1) as f64);
                    let step = (dx * dx + dy * dy).sqrt();
                    assert!(step <= 3.5 || dx == 0.0 || dy == 0.0, "a {step} px step at {scale}");
                }
            }
        }
        assert_eq!(pill_region((0.0, 6.0, 112.0, 0.0, 28.0), 17.0, 1.0), None);
        assert_eq!(pill_region((0.0, 6.0, 112.0, 34.0, 28.0), 17.0, f64::NAN), None);
    }

    #[test]
    fn the_radius_never_exceeds_the_island() {
        let (_, top, _, _, d) = region((0.0, 0.0, 288.0, 10.0, 14.0), 1.0).unwrap();
        assert_eq!(d, 20);
        assert_eq!(top, -20);
    }
}
