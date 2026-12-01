//! The title bar and taskbar icon of this process's window.
//!
//! Set through Win32 because the window library ignores images built at run
//! time: they have no cache key, so it never sees the icon change.

use std::cell::Cell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, FindWindowW, GetWindowThreadProcessId, SendMessageW, HICON, ICON_BIG,
    ICON_SMALL, WM_SETICON,
};

use crate::model::Light;

thread_local! {
    /// The icon in use, so it is rebuilt only when the state changes.
    static CURRENT: Cell<Option<(Light, HICON)>> = const { Cell::new(None) };
}

/// Puts the icon for the headset state on the window called `title`. Does
/// nothing while this process has no such window yet. UI thread only.
pub fn set(title: PCWSTR, light: Light) {
    let previous = CURRENT.get();
    if previous.is_some_and(|(applied, _)| applied == light) {
        return;
    }
    // SAFETY: plain window calls; the pixel buffers have the size announced.
    unsafe {
        let Ok(window) = FindWindowW(PCWSTR::null(), title) else {
            return;
        };
        let mut owner = 0;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner != GetCurrentProcessId() {
            return;
        }
        const SIZE: u32 = 64;
        let pixels = bgra(crate::icon::rgba(SIZE, light));
        // With 32 bits per pixel the alpha channel does the masking.
        let mask = [0u8; (SIZE * SIZE / 8) as usize];
        let size = SIZE as i32;
        let Ok(icon) = CreateIcon(None, size, size, 1, 32, mask.as_ptr(), pixels.as_ptr()) else {
            return;
        };
        for which in [ICON_SMALL, ICON_BIG] {
            let (kind, handle) = (WPARAM(which as usize), LPARAM(icon.0 as isize));
            SendMessageW(window, WM_SETICON, Some(kind), Some(handle));
        }
        if let Some((_, old)) = previous {
            let _ = DestroyIcon(old);
        }
        CURRENT.set(Some((light, icon)));
    }
}

/// Windows wants the blue channel first.
fn bgra(mut pixels: Vec<u8>) -> Vec<u8> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn red_and_blue_trade_places() {
        assert_eq!(bgra(vec![1, 2, 3, 4, 5, 6, 7, 8]), [3, 2, 1, 4, 7, 6, 5, 8]);
    }
}
