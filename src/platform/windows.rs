//! Per-Monitor V2 client capture and guarded native input.

mod capture;
mod coordinates;
mod target;

use std::sync::atomic::{AtomicU64, Ordering};

use windows::{
    Win32::{
        Foundation::{E_FAIL, POINT, RECT},
        UI::{
            HiDpi::{
                AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
                GetThreadDpiAwarenessContext,
            },
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, IsWindowEnabled, MOUSE_EVENT_FLAGS,
                MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
                MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
                SendInput, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
            },
            WindowsAndMessaging::{
                GA_ROOT, GUI_INMENUMODE, GUI_INMOVESIZE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE,
                GUITHREADINFO, GetAncestor, GetClipCursor, GetCursorPos, GetGUIThreadInfo,
                GetSystemMetrics, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
                SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WindowFromPoint,
            },
        },
    },
    core::{Error, Result},
};

use crate::vision::Frame;

use capture::CaptureBuffer;
pub use coordinates::PhysicalRect;
use target::{Selector, Target, is_uncovered};

static NEXT_CAPTURE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSnapshot {
    target: Target,
    capture_id: u64,
}

impl WindowSnapshot {
    pub fn rect(self) -> PhysicalRect {
        self.target.rect
    }

    pub fn dpi(self) -> u32 {
        self.target.dpi
    }

    /// Compare identity and physical geometry without comparing capture IDs.
    pub(crate) fn same_target(self, other: Self) -> bool {
        self.target == other.target
    }
}

pub struct ClientCapture<'a> {
    pub frame: Frame<'a>,
    pub window: WindowSnapshot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickOutcome {
    Sent,
    Unavailable,
    EmergencyStop,
}

/// Use from a single Per-Monitor V2 worker. Construction does not capture or send input.
#[derive(Default)]
pub struct Desktop {
    selector: Selector,
    buffer: CaptureBuffer,
    last_capture: Option<WindowSnapshot>,
}

impl Desktop {
    pub fn client_present(&self) -> Result<bool> {
        self.selector.client_present()
    }

    pub fn capture_client(&mut self) -> Result<Option<ClientCapture<'_>>> {
        self.last_capture = None;
        require_physical_coordinates()?;
        let Some(target) = self.selector.find()? else {
            return Ok(None);
        };
        if !is_uncovered(target) {
            return Ok(None);
        }
        self.buffer.capture(target.rect)?;
        if !self.selector.unchanged(target) || !is_uncovered(target) {
            return Ok(None);
        }
        let capture_id = NEXT_CAPTURE_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| Error::new(E_FAIL, "capture IDs exhausted"))?;
        let window = WindowSnapshot { target, capture_id };
        self.last_capture = Some(window);
        Ok(Some(ClientCapture {
            frame: self.buffer.frame(),
            window,
        }))
    }

    /// Click a frame-relative pixel only while its latest capture is still valid.
    /// A snapshot can be used for at most one attempt, including a failed attempt.
    pub fn click(&mut self, window: WindowSnapshot, center: [u32; 2]) -> Result<ClickOutcome> {
        let target = self.take_capture(window);
        require_physical_coordinates()?;
        if emergency_stop_requested()? {
            return Ok(ClickOutcome::EmergencyStop);
        }
        let Some(target) = target else {
            return Ok(ClickOutcome::Unavailable);
        };
        let Some(coordinates) = self.click_coordinates(target, center) else {
            return Ok(ClickOutcome::Unavailable);
        };
        if emergency_stop_requested()? {
            return Ok(ClickOutcome::EmergencyStop);
        }
        send_click(coordinates)?;
        Ok(ClickOutcome::Sent)
    }

    fn take_capture(&mut self, window: WindowSnapshot) -> Option<Target> {
        self.last_capture
            .take()
            .filter(|latest| *latest == window)
            .map(|latest| latest.target)
    }

    fn click_coordinates(&self, target: Target, center: [u32; 2]) -> Option<[i32; 2]> {
        let point = target.rect.point(center)?;
        let desktop = virtual_desktop()?;
        let normalized = desktop.absolute_mouse(point)?;
        if !self.selector.unchanged(target) || !is_uncovered(target) {
            return None;
        }
        if !cursor_can_move_to(point) || !gui_can_click(target.thread) {
            return None;
        }
        // Hit testing catches a different top-level window at the intended pixel.
        let hits_client = unsafe {
            IsWindowEnabled(target.hwnd).as_bool()
                && GetAncestor(WindowFromPoint(point), GA_ROOT) == target.hwnd
        };
        (hits_client && virtual_desktop() == Some(desktop)).then_some(normalized)
    }
}

fn require_physical_coordinates() -> Result<()> {
    let per_monitor = unsafe {
        AreDpiAwarenessContextsEqual(
            GetThreadDpiAwarenessContext(),
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        )
    };
    if !per_monitor.as_bool() {
        return Err(Error::new(
            E_FAIL,
            "desktop worker is not Per-Monitor V2 DPI aware",
        ));
    }
    Ok(())
}

fn virtual_desktop() -> Option<PhysicalRect> {
    unsafe {
        PhysicalRect::from_origin_size(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// PyAutoGUI-compatible primary-monitor corner stop.
pub fn emergency_stop_requested() -> Result<bool> {
    require_physical_coordinates()?;
    let mut cursor = POINT::default();
    unsafe {
        GetCursorPos(&mut cursor)?;
        Ok(
            (cursor.x == 0 || cursor.x == GetSystemMetrics(SM_CXSCREEN) - 1)
                && (cursor.y == 0 || cursor.y == GetSystemMetrics(SM_CYSCREEN) - 1),
        )
    }
}

fn cursor_can_move_to(point: POINT) -> bool {
    let mut clip = RECT::default();
    unsafe { GetClipCursor(&mut clip) }.is_ok() && PhysicalRect::from(clip).contains_point(point)
}

fn gui_can_click(thread: u32) -> bool {
    for thread in [0, thread] {
        let mut state = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let blocking = GUI_INMOVESIZE | GUI_INMENUMODE | GUI_SYSTEMMENUMODE | GUI_POPUPMENUMODE;
        if unsafe { GetGUIThreadInfo(thread, &mut state) }.is_err()
            || !state.hwndCapture.is_invalid()
            || (state.flags & blocking).0 != 0
        {
            return false;
        }
    }
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
        .into_iter()
        .all(|button| (unsafe { GetAsyncKeyState(i32::from(button.0)) }) >= 0)
}

fn send_click([x, y]: [i32; 2]) -> Result<()> {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (down, up) = if swapped {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    let events = [
        mouse_event(
            x,
            y,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        ),
        mouse_event(0, 0, down),
        mouse_event(0, 0, up),
    ];
    let count = unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
    if count != events.len() as u32 {
        if count == 2 {
            // The down event was queued without its up event.
            unsafe { SendInput(&events[2..], size_of::<INPUT>() as i32) };
        }
        return Err(Error::new(
            E_FAIL,
            "Windows did not queue the complete click",
        ));
    }
    Ok(())
}

fn mouse_event(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

#[cfg(test)]
mod tests;
