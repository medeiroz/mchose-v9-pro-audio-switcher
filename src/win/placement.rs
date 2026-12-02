//! Where the window opens: the bottom right corner, or where the user last
//! dragged it.
//!
//! A hook on the window's own thread sees its messages: the window is moved just
//! before it first shows, so it never jumps on screen, and its position is
//! saved when the user lets go of it.

use std::cell::Cell;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONULL,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetWindow, GetWindowLongW, GetWindowRect, IsZoomed, SetWindowPos,
    SetWindowsHookExW, SystemParametersInfoW, CWPSTRUCT, GWL_STYLE, GW_OWNER, HC_ACTION, HOOKPROC,
    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WH_CALLWNDPROC, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_SHOWWINDOW, WS_CAPTION,
};

use crate::i18n;
use crate::model::Point;
use crate::store::{Store, WINDOW};

/// Distance from the edges of the screen in the default corner.
const MARGIN: i32 = 8;
/// How far below the top of the window its title bar surely is.
const TITLE_BAR: i32 = 15;
/// More than the invisible resize border Windows adds around a window.
const FRAME: i32 = 16;

/// A rectangle of the screen, in pixels.
#[derive(Clone, Copy)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Where a window of `size` opens: the saved position while the middle of its
/// title bar is on a screen, pulled into that screen if the window no longer
/// fits there; otherwise the bottom right corner of `work`.
pub fn position(
    saved: Option<Point>,
    (width, height): (i32, i32),
    work: Area,
    screen_at: impl Fn(Point) -> Option<Area>,
) -> Point {
    let restored = saved.and_then(|p| {
        let screen = screen_at(Point {
            x: p.x + width / 2,
            y: p.y + TITLE_BAR,
        })?;
        Some(Point {
            x: fit(p.x, width, screen.left, screen.right),
            y: fit(p.y, height, screen.top, screen.bottom),
        })
    });
    restored.unwrap_or(Point {
        x: (work.right - width - MARGIN).max(work.left),
        y: (work.bottom - height - MARGIN).max(work.top),
    })
}

/// One axis of a saved position: kept while the window is within the screen,
/// give or take its invisible frame, and otherwise brought inside it.
fn fit(at: i32, size: i32, start: i32, end: i32) -> i32 {
    if (start - FRAME..=end - size + FRAME).contains(&at) {
        at
    } else {
        at.clamp(start, (end - size).max(start))
    }
}

/// Where a window of `size` sits in the middle of `work`; on a screen smaller
/// than the window its top left corner stays visible.
pub fn centered((width, height): (i32, i32), work: Area) -> Point {
    Point {
        x: (work.left + (work.right - work.left - width) / 2).max(work.left),
        y: (work.top + (work.bottom - work.top - height) / 2).max(work.top),
    }
}

/// The position to remember when a move or resize ends. A click on the title
/// bar, a resize that keeps the corner and a maximized window are not drags.
pub fn dragged(before: Option<Point>, after: Point, maximized: bool) -> Option<Point> {
    (!maximized && before.is_some_and(|before| before != after)).then_some(after)
}

thread_local! {
    /// The window was already put in its place.
    static PLACED: Cell<bool> = const { Cell::new(false) };
    /// The popup was already centered.
    static CENTERED: Cell<bool> = const { Cell::new(false) };
    /// Where the window was when the user took hold of it.
    static DRAG_START: Cell<Option<Point>> = const { Cell::new(None) };
}

/// Looks after the position of the window of this thread. Call it before the
/// window shows; it lasts as long as the thread.
pub fn remember() -> Result<()> {
    hook(Some(on_message))
}

/// For a window with nothing to remember, such as the update popup: it opens
/// in the middle of the screen. Call it before the window shows; it lasts as
/// long as the thread.
pub fn center_on_first_show() -> Result<()> {
    hook(Some(on_popup_message))
}

fn hook(procedure: HOOKPROC) -> Result<()> {
    // SAFETY: a hook on the calling thread alone needs no module handle.
    unsafe { SetWindowsHookExW(WH_CALLWNDPROC, procedure, None, GetCurrentThreadId()) }
        .context(i18n::current().watching_window)?;
    Ok(())
}

/// Called by Windows before a window of this thread receives a sent message.
unsafe extern "system" fn on_popup_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: with HC_ACTION `lparam` points to the message being sent.
        let message = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
        if message.message == WM_SHOWWINDOW
            && message.wParam.0 != 0
            && is_main(message.hwnd)
            && !CENTERED.replace(true)
        {
            place_with(message.hwnd, centered);
        }
    }
    // SAFETY: the arguments are passed on as received.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Called by Windows before a window of this thread receives a sent message.
unsafe extern "system" fn on_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: with HC_ACTION `lparam` points to the message being sent.
        handle(unsafe { &*(lparam.0 as *const CWPSTRUCT) });
    }
    // SAFETY: the arguments are passed on as received.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn handle(message: &CWPSTRUCT) {
    let window = message.hwnd;
    match message.message {
        WM_SHOWWINDOW if message.wParam.0 != 0 && is_main(window) => {
            if !PLACED.replace(true) {
                place(window);
            }
        }
        WM_ENTERSIZEMOVE if is_main(window) => DRAG_START.set(corner(window)),
        WM_EXITSIZEMOVE if is_main(window) => {
            let before = DRAG_START.take();
            let Some(after) = corner(window) else { return };
            // SAFETY: only asks about the window.
            let maximized = unsafe { IsZoomed(window) }.as_bool();
            if let Some(position) = dragged(before, after, maximized) {
                let store = Store::new(Store::default_dir());
                if let Err(e) = store.save(WINDOW, &Some(position)) {
                    store.log(&format!("{e:#}"));
                }
            }
        }
        _ => {}
    }
}

/// The app's window, as opposed to the helper windows the libraries create:
/// it has a title bar and no owner. Its title may not be set yet.
fn is_main(window: HWND) -> bool {
    // SAFETY: plain queries about a window that is receiving a message.
    unsafe {
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        style & WS_CAPTION.0 == WS_CAPTION.0 && GetWindow(window, GW_OWNER).is_err()
    }
}

/// The top left corner of the window.
fn corner(window: HWND) -> Option<Point> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid output.
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some(Point {
        x: rect.left,
        y: rect.top,
    })
}

fn area(r: RECT) -> Area {
    Area {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// The work area (without the taskbar) of the monitor under a point; `None`
/// when no monitor is there.
fn work_area_at(p: Point) -> Option<Area> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the point is passed by value; `info` is a valid output that
    // announces its size. A null monitor makes the second call fail.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: p.x, y: p.y }, MONITOR_DEFAULTTONULL);
        GetMonitorInfoW(monitor, &mut info)
            .as_bool()
            .then(|| area(info.rcWork))
    }
}

/// Moves the window to where it opens. On any failure it stays where it is.
fn place(window: HWND) {
    let saved = Store::new(Store::default_dir()).load(WINDOW);
    place_with(window, |size, work| {
        position(saved, size, work, work_area_at)
    });
}

/// Moves the window to the position `choose` gives for its size and the work
/// area of the primary monitor. On any failure it stays where it is.
fn place_with(window: HWND, choose: impl FnOnce((i32, i32), Area) -> Point) {
    let (mut rect, mut work) = (RECT::default(), RECT::default());
    // SAFETY: both rectangles are valid outputs of the size each call writes.
    // The work area is that of the primary monitor, without the taskbar.
    let found = unsafe {
        GetWindowRect(window, &mut rect).and_then(|()| {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        })
    };
    if found.is_err() {
        return;
    }
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    let to = choose(size, area(work));
    // SAFETY: only moves the window.
    let _ = unsafe {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(window, None, to.x, to.y, 0, 0, flags)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Area = Area {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    const CORNER: Point = Point { x: 1432, y: 712 }; // 8 px from the right and bottom

    /// A single screen with this work area, wherever the point is.
    fn only(area: Area) -> impl Fn(Point) -> Option<Area> {
        move |_| Some(area)
    }

    /// Where a 480 x 320 window saved at `x, y` opens on a single screen.
    fn reopened(x: i32, y: i32, screen: Area) -> Point {
        position(Some(Point { x, y }), (480, 320), screen, only(screen))
    }

    #[test]
    fn opens_in_the_bottom_right_corner_until_dragged() {
        assert_eq!(position(None, (480, 320), WORK, only(WORK)), CORNER);
    }

    #[test]
    fn a_remembered_position_holds_while_its_title_bar_is_on_a_screen() {
        let left = Area {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let saved = Point { x: -1500, y: 100 };
        // the point tested is x + width / 2, y + 15
        let title = |p| (p == Point { x: -1260, y: 115 }).then_some(left);
        assert_eq!(position(Some(saved), (480, 320), WORK, title), saved);
        assert_eq!(position(Some(saved), (480, 320), WORK, |_| None), CORNER);
    }

    #[test]
    fn a_window_that_no_longer_fits_is_pulled_back_into_its_screen() {
        // saved on a larger resolution, past the right and bottom edges
        let low = Area {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        };
        assert_eq!(reopened(900, 600, low), Point { x: 800, y: 400 });
        assert_eq!(reopened(-200, -100, low), Point { x: 0, y: 0 });
    }

    #[test]
    fn the_invisible_frame_may_cross_the_edges() {
        // flush with an edge, Windows leaves the window's frame just outside it
        assert_eq!(reopened(-7, 300, WORK), Point { x: -7, y: 300 });
        assert_eq!(reopened(1447, 727, WORK), Point { x: 1447, y: 727 });
    }

    #[test]
    fn a_screen_smaller_than_the_window_keeps_the_top_left_visible() {
        let small = Area {
            left: 0,
            top: 0,
            right: 300,
            bottom: 200,
        };
        assert_eq!(
            position(None, (480, 320), small, only(small)),
            Point { x: 0, y: 0 }
        );
        assert_eq!(reopened(-100, 40, small), Point { x: 0, y: 0 });
    }

    #[test]
    fn a_centered_window_sits_in_the_middle_of_the_work_area() {
        assert_eq!(centered((420, 160), WORK), Point { x: 750, y: 440 });
        // the work area of a second monitor, left of the first one
        let left = Area {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        assert_eq!(centered((420, 160), left), Point { x: -1170, y: 440 });
    }

    #[test]
    fn a_centered_window_larger_than_the_screen_keeps_its_top_left_visible() {
        let small = Area {
            left: 0,
            top: 0,
            right: 300,
            bottom: 200,
        };
        assert_eq!(centered((480, 320), small), Point { x: 0, y: 0 });
    }

    #[test]
    fn only_a_real_drag_is_remembered() {
        let (a, b) = (Point { x: 10, y: 10 }, Point { x: 50, y: 10 });
        assert_eq!(dragged(Some(a), b, false), Some(b));
        assert_eq!(dragged(Some(a), a, false), None, "a click on the title bar");
        assert_eq!(dragged(Some(a), b, true), None, "maximized");
        assert_eq!(dragged(None, b, false), None);
    }
}
