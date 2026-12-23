use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::DwmFlush,
            Gdi::{
                BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, EnumDisplayMonitors,
                FillRect, HDC, HMONITOR, PAINTSTRUCT, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::SetThreadDpiAwarenessContext,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
                HWND_TOPMOST, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SW_HIDE,
                SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetCursorPos, SetWindowPos,
                ShowWindow, TranslateMessage, UnregisterClassW, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSW, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{BOOL, PCWSTR, w},
};

use super::{target::monitor_rect, *};

const FIXTURE_CLASS: PCWSTR = w!("LoLAutoQueueCaptureFixture");

thread_local! {
    static BUTTON_DOWN: Cell<Option<(i16, i16)>> = const { Cell::new(None) };
    static BUTTON_UP: Cell<Option<(i16, i16)>> = const { Cell::new(None) };
    static INVERT_PAINT: Cell<bool> = const { Cell::new(false) };
}

#[test]
#[ignore = "requires an interactive Windows desktop; real input is opt-in"]
fn controlled_windows_desktop() {
    let saved_dpi =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    require_physical_coordinates().unwrap();
    let run_input = std::env::var("LOLAQ_TEST_INPUT").as_deref() == Ok("1");
    let class = TestClass::new();
    let monitors = monitors();
    assert!(!monitors.is_empty());
    for monitor in monitors {
        let left = monitor.left + 90;
        let top = monitor.top + 90;
        let mut window = class.window(left, top, 240, 120);
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(window.0) };
        let width = 240 * dpi as i32 / 96;
        let height = 120 * dpi as i32 / 96;
        window.place(left, top, width, height);
        assert!(Selector::LeagueClient.inspect(window.0).is_none());
        let mut desktop = Desktop {
            selector: Selector::OwnedFixture(window.0),
            ..Desktop::default()
        };

        let first = desktop.capture_client().unwrap().expect("visible fixture");
        let first_buffer = first.frame.pixels().as_ptr();
        let mut other = Desktop {
            selector: Selector::OwnedFixture(window.0),
            ..Desktop::default()
        };
        INVERT_PAINT.set(true);
        window.refresh();
        let other_first = other.capture_client().unwrap().expect("same fixture");
        assert_ne!(&first.frame.pixels()[..3], &other_first.frame.pixels()[..3]);
        assert_eq!(first.window.target, other_first.window.target);
        assert_ne!(first.window, other_first.window);
        assert!(other.take_capture(first.window).is_none());
        INVERT_PAINT.set(false);
        window.refresh();
        let second = desktop.capture_client().unwrap().expect("repeated capture");
        let second_buffer = second.frame.pixels();
        assert_eq!(first_buffer, second_buffer.as_ptr());
        assert_eq!(second.frame.dimensions(), (width as u32, height as u32));
        assert_eq!(&second_buffer[..3], &[0, 0, 255]);
        assert_eq!(
            &second_buffer[width as usize * (height as usize - 1) * 4..][..3],
            &[255, 0, 0]
        );
        let snapshot = second.window;
        assert_eq!(
            (snapshot.rect().left, snapshot.rect().top, snapshot.dpi()),
            (left, top, dpi)
        );
        let center = [width as u32 / 2 + 3, height as u32 / 2 - 7];
        assert!(
            desktop
                .click_coordinates(snapshot.target, [width as u32, 0])
                .is_none()
        );
        assert!(desktop.click_coordinates(snapshot.target, center).is_some());
        let mut observed = None;
        if run_input {
            observed = Some(click_fixture(&mut desktop, snapshot, center));
        }
        let target = desktop.capture_client().unwrap().unwrap().window;
        let overlay = class.window(left + 10, top + 10, width, height);
        assert!(desktop.click_coordinates(target.target, center).is_none());
        assert!(desktop.capture_client().unwrap().is_none());
        assert!(desktop.last_capture.is_none());
        drop(overlay);
        window.refresh();

        let target = desktop.capture_client().unwrap().unwrap().window;
        window.place(left + 36, top + 16, width, height);
        assert!(desktop.click_coordinates(target.target, center).is_none());
        let moved = desktop.capture_client().unwrap().unwrap().window;
        assert_eq!(moved.rect().left, left + 36);
        let _ = unsafe { ShowWindow(window.0, SW_SHOWMINNOACTIVE) };
        pump_messages();
        assert!(desktop.click_coordinates(moved.target, center).is_none());
        assert!(desktop.capture_client().unwrap().is_none());

        let _ = unsafe { ShowWindow(window.0, SW_SHOWNOACTIVATE) };
        window.place(left, top, width, height);
        let restored = desktop.capture_client().unwrap().unwrap().window;
        let _ = unsafe { ShowWindow(window.0, SW_HIDE) };
        assert!(desktop.capture_client().unwrap().is_none());
        window.close();
        assert!(desktop.click_coordinates(restored.target, center).is_none());
        assert!(desktop.capture_client().unwrap().is_none());
        println!(
            "monitor {monitor:?}: client ({left}, {top}) {width}x{height} at DPI {dpi}; click={observed:?}; overlay, moved, minimized, hidden and closed rejected"
        );
    }
    unsafe { SetThreadDpiAwarenessContext(saved_dpi) };
}

fn click_fixture(desktop: &mut Desktop, snapshot: WindowSnapshot, center: [u32; 2]) -> (i16, i16) {
    BUTTON_DOWN.set(None);
    BUTTON_UP.set(None);
    let point = snapshot.rect().point(center).unwrap();
    let mut prior = POINT::default();
    unsafe { GetCursorPos(&mut prior) }.unwrap();
    let _restore = CursorRestore {
        prior,
        target: point,
    };
    assert_eq!(desktop.click(snapshot, center).unwrap(), ClickOutcome::Sent);
    let until = Instant::now() + Duration::from_secs(2);
    while BUTTON_UP.get().is_none() && Instant::now() < until {
        pump_messages();
        std::thread::sleep(Duration::from_millis(1));
    }
    let expected = (center[0] as i16, center[1] as i16);
    assert_eq!(BUTTON_DOWN.get(), Some(expected));
    assert_eq!(BUTTON_UP.get(), Some(expected));
    assert_eq!(
        desktop.click(snapshot, center).unwrap(),
        ClickOutcome::Unavailable
    );
    expected
}

struct CursorRestore {
    prior: POINT,
    target: POINT,
}

impl Drop for CursorRestore {
    fn drop(&mut self) {
        let mut current = POINT::default();
        if unsafe { GetCursorPos(&mut current) }.is_ok() && current == self.target {
            let _ = unsafe { SetCursorPos(self.prior.x, self.prior.y) };
        }
    }
}

fn monitors() -> Vec<PhysicalRect> {
    let mut monitors = Vec::new();
    let context = LPARAM((&mut monitors as *mut Vec<PhysicalRect>) as isize);
    assert!(unsafe { EnumDisplayMonitors(None, None, Some(add_monitor), context) }.as_bool());
    monitors
}

unsafe extern "system" fn add_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    context: LPARAM,
) -> BOOL {
    let monitors = unsafe { &mut *(context.0 as *mut Vec<PhysicalRect>) };
    if let Some(rect) = monitor_rect(monitor) {
        monitors.push(rect);
    }
    BOOL(1)
}

struct TestClass(HINSTANCE);

impl TestClass {
    fn new() -> Self {
        let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap();
        let instance = HINSTANCE(module.0);
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: FIXTURE_CLASS,
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        };
        assert_ne!(unsafe { RegisterClassW(&class) }, 0);
        Self(instance)
    }

    fn window(&self, x: i32, y: i32, width: i32, height: i32) -> FixtureWindow {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                FIXTURE_CLASS,
                w!("League of Legends"),
                WS_POPUP,
                x,
                y,
                width,
                height,
                None,
                None,
                Some(self.0),
                None,
            )
        }
        .unwrap();
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        let window = FixtureWindow(hwnd);
        window.refresh();
        window
    }
}

impl Drop for TestClass {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterClassW(FIXTURE_CLASS, Some(self.0)) };
    }
}

struct FixtureWindow(HWND);

impl FixtureWindow {
    fn refresh(&self) {
        unsafe {
            assert!(
                RedrawWindow(Some(self.0), None, None, RDW_INVALIDATE | RDW_UPDATENOW).as_bool()
            );
            DwmFlush().unwrap();
        }
        pump_messages();
    }

    fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        unsafe {
            SetWindowPos(
                self.0,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE,
            )
        }
        .unwrap();
        self.refresh();
    }

    fn close(&mut self) {
        unsafe { DestroyWindow(self.0) }.unwrap();
        self.0 = HWND::default();
    }
}

impl Drop for FixtureWindow {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
}

fn pump_messages() {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let mut rect = RECT::default();
            unsafe {
                let dc = BeginPaint(hwnd, &mut paint);
                if GetClientRect(hwnd, &mut rect).is_ok() {
                    let mid = rect.bottom / 2;
                    let colors = if INVERT_PAINT.get() {
                        [0xFF0000, 0xFF]
                    } else {
                        [0xFF, 0xFF0000]
                    };
                    for (top, bottom, rgb) in [(0, mid, colors[0]), (mid, rect.bottom, colors[1])] {
                        rect.top = top;
                        let band = RECT { bottom, ..rect };
                        let brush = CreateSolidBrush(COLORREF(rgb));
                        FillRect(dc, &band, brush);
                        let _ = DeleteObject(brush.into());
                    }
                }
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP => {
            let point = (lparam.0 as i16, (lparam.0 >> 16) as i16);
            if matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
                BUTTON_DOWN.set(Some(point));
            } else {
                BUTTON_UP.set(Some(point));
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}
