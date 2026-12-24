// Files dragged onto the native pill (Windows): an OLE drop target on the
// pill's window and on the drop panel's, so Explorer's folder views (classic
// and WinUI) can drop on them — the web island needed WebView2's own drop
// for that (webview_drop.rs). Only file lists (CF_HDROP) are taken; anything
// else shows "no drop". What happens is the caller's (`on`): the drop panel
// opens over Enter, and a drop becomes the dropped file.

use windows::core::{implement, Ref, Result};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

#[derive(Debug, Clone, PartialEq)]
pub enum DropEvent {
    /// Files came over the window.
    Enter,
    /// They left it (to another of ours, or away).
    Leave,
    /// Dropped: their paths.
    Drop(Vec<String>),
}

#[implement(IDropTarget)]
struct Target {
    /// Answers each event; true: files are welcome here now.
    on: fn(DropEvent) -> bool,
    accepting: std::cell::Cell<bool>,
}

fn files() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

fn has_files(data: &IDataObject) -> bool {
    unsafe { data.QueryGetData(&files()).is_ok() }
}

/// The dropped paths (CF_HDROP).
fn paths(data: &IDataObject) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let Ok(mut medium) = data.GetData(&files()) else { return out };
        let hdrop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        for i in 0..count.min(64) {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            let got = DragQueryFileW(hdrop, i, Some(&mut buf)) as usize;
            out.push(String::from_utf16_lossy(&buf[..got.min(len)]));
        }
        ReleaseStgMedium(&mut medium);
    }
    out
}

fn effect(on: bool) -> DROPEFFECT {
    if on { DROPEFFECT_COPY } else { DROPEFFECT_NONE }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<'_, IDataObject>, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let on = data.as_ref().is_some_and(has_files) && (self.on)(DropEvent::Enter);
        self.accepting.set(on);
        if !out.is_null() {
            unsafe { *out = effect(on) };
        }
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        if !out.is_null() {
            unsafe { *out = effect(self.accepting.get()) };
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.accepting.replace(false) {
            (self.on)(DropEvent::Leave);
        }
        Ok(())
    }

    fn Drop(&self, data: Ref<'_, IDataObject>, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let list = if self.accepting.replace(false) { data.as_ref().map(paths).unwrap_or_default() } else { Vec::new() };
        let on = !list.is_empty() && (self.on)(DropEvent::Drop(list));
        if !out.is_null() {
            unsafe { *out = effect(on) };
        }
        Ok(())
    }
}

/// Makes `hwnd` take dropped files. Main thread (OLE calls back on it, inside the drag's loop).
pub fn register(hwnd: HWND, on: fn(DropEvent) -> bool) -> bool {
    unsafe {
        // Already done by Tauri on this thread, usually: then it only counts once more.
        let _ = OleInitialize(None);
        let target: IDropTarget = Target { on, accepting: std::cell::Cell::new(false) }.into();
        match RegisterDragDrop(hwnd, &target) {
            Ok(()) => true,
            Err(e) => {
                crate::log::line(format!("native island: files can't be dropped on it ({e})"));
                false
            }
        }
    }
}

pub fn revoke(hwnd: HWND) {
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
}
