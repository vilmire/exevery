//! Quartz reports desktop coordinates in points. A scaled mode's backing
//! pixels need not be the panel's native pixels.
use super::Variables;
use std::ffi::c_void;

#[repr(C)]
struct Size {
    width: f64,
    height: f64,
}
#[repr(C)]
struct Bounds {
    x: f64,
    y: f64,
    size: Size,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetOnlineDisplayList(capacity: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(id: u32) -> Bounds;
    fn CGDisplayScreenSize(id: u32) -> Size;
    fn CGDisplayRotation(id: u32) -> f64;
    fn CGDisplayIsBuiltin(id: u32) -> u32;
    fn CGDisplayIsActive(id: u32) -> u32;
    fn CGDisplayIsInMirrorSet(id: u32) -> u32;
    fn CGDisplayCopyDisplayMode(id: u32) -> *mut c_void;
    fn CGDisplayModeGetPixelWidth(mode: *mut c_void) -> usize;
    fn CGDisplayModeGetPixelHeight(mode: *mut c_void) -> usize;
    fn CGDisplayModeGetRefreshRate(mode: *mut c_void) -> f64;
    fn CGDisplayModeRelease(mode: *mut c_void);
}

pub(super) fn append(values: &mut Variables) {
    let mut ids = [0u32; 64];
    let mut count = 0;
    // SAFETY: Quartz writes at most capacity ids. A disconnected display
    // may return no current mode. Each copied mode is released once.
    unsafe {
        if CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) != 0 {
            return;
        }
        let main = CGMainDisplayID();
        let ids = &mut ids[..count as usize];
        ids.sort_by_key(|id| *id != main);
        values.insert("MAC_DISPLAY_COUNT".into(), count.to_string());
        for (index, &id) in ids.iter().enumerate() {
            let mut add = |key: &str, value: String| {
                values.insert(format!("MAC_DISPLAY_{}_{key}", index + 1), value.clone());
                if id == main {
                    values.insert(format!("MAC_DISPLAY_{key}"), value);
                }
            };
            let b = CGDisplayBounds(id);
            let mm = CGDisplayScreenSize(id);
            add("MAIN", u8::from(id == main).to_string());
            add("BUILTIN", CGDisplayIsBuiltin(id).to_string());
            add("ACTIVE", CGDisplayIsActive(id).to_string());
            add("MIRRORED", CGDisplayIsInMirrorSet(id).to_string());
            add("ROTATION", CGDisplayRotation(id).to_string());
            add("X", b.x.to_string());
            add("Y", b.y.to_string());
            if b.size.width > 0. && b.size.height > 0. {
                add("WIDTH", b.size.width.to_string());
                add("HEIGHT", b.size.height.to_string());
            }
            if mm.width > 0. && mm.height > 0. {
                add("WIDTH_MM", mm.width.to_string());
                add("HEIGHT_MM", mm.height.to_string());
            }
            let mode = CGDisplayCopyDisplayMode(id);
            if mode.is_null() {
                continue;
            }
            let w = CGDisplayModeGetPixelWidth(mode);
            let h = CGDisplayModeGetPixelHeight(mode);
            let hz = CGDisplayModeGetRefreshRate(mode);
            CGDisplayModeRelease(mode);
            if w > 0 && h > 0 {
                add("PIXEL_WIDTH", w.to_string());
                add("PIXEL_HEIGHT", h.to_string());
                if b.size.width > 0. {
                    add("SCALE", (w as f64 / b.size.width).to_string());
                }
            }
            if hz > 0. && hz.is_finite() {
                add("REFRESH_HZ", hz.to_string());
            }
        }
    }
}
