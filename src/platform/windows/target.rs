use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::Path};

use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{
                ClientToScreen, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO,
                MonitorFromRect,
            },
        },
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                EnumWindows, GA_ROOT, GA_ROOTOWNER, GW_HWNDNEXT, GetAncestor, GetClassNameW,
                GetClientRect, GetTopWindow, GetWindow, GetWindowRect, GetWindowThreadProcessId,
                IsHungAppWindow, IsIconic, IsWindowVisible,
            },
        },
    },
    core::{BOOL, PWSTR, Result},
};

use crate::vision::supported_pixels;

use super::PhysicalRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub hwnd: HWND,
    pub thread: u32,
    process: u32,
    creation_time: u64,
    pub rect: PhysicalRect,
    pub dpi: u32,
    monitor: HMONITOR,
}

#[derive(Clone, Copy, Default)]
pub(super) enum Selector {
    #[default]
    LeagueClient,
    #[cfg(test)]
    OwnedFixture(HWND),
}

impl Selector {
    pub fn client_present(self) -> Result<bool> {
        let mut windows = Vec::new();
        unsafe {
            EnumWindows(
                Some(collect_windows),
                LPARAM((&mut windows as *mut Vec<HWND>) as isize),
            )?;
        }
        let mut inaccessible = None;
        for hwnd in windows {
            #[cfg(test)]
            if let Self::OwnedFixture(expected) = self {
                if hwnd == expected {
                    return Ok(true);
                }
                continue;
            }
            if !is_client_class(hwnd) {
                continue;
            }
            let mut process = 0;
            if unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) } == 0 || process == 0 {
                continue;
            }
            let handle =
                match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) } {
                    Ok(handle) => ProcessHandle(handle),
                    Err(error) => {
                        inaccessible = Some(error);
                        continue;
                    }
                };
            if is_client_process(&handle) {
                return Ok(true);
            }
        }
        match inaccessible {
            Some(error) => Err(error),
            None => Ok(false),
        }
    }

    pub fn find(self) -> Result<Option<Target>> {
        #[cfg(test)]
        if let Self::OwnedFixture(hwnd) = self {
            return Ok(self.inspect(hwnd));
        }
        let mut windows = Vec::new();
        unsafe {
            EnumWindows(
                Some(collect_windows),
                LPARAM((&mut windows as *mut Vec<HWND>) as isize),
            )?;
        }
        let mut result = None;
        for hwnd in windows {
            if let Some(target) = self.inspect(hwnd)
                && result.replace(target).is_some()
            {
                return Ok(None);
            }
        }
        Ok(result)
    }

    pub fn unchanged(self, target: Target) -> bool {
        self.inspect(target.hwnd) == Some(target)
    }

    pub(super) fn inspect(self, hwnd: HWND) -> Option<Target> {
        unsafe {
            if !visible(hwnd)
                || cloaked(hwnd) != Some(false)
                || IsHungAppWindow(hwnd).as_bool()
                || GetAncestor(hwnd, GA_ROOT) != hwnd
                || GetAncestor(hwnd, GA_ROOTOWNER) != hwnd
            {
                return None;
            }
        }
        if matches!(self, Self::LeagueClient) && !is_client_class(hwnd) {
            return None;
        }

        let (mut process, mut confirmed_process) = (0, 0);
        let thread = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
        if thread == 0 || process == 0 {
            return None;
        }
        let handle = ProcessHandle(
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.ok()?,
        );
        match self {
            Self::LeagueClient if !is_client_process(&handle) => return None,
            #[cfg(test)]
            Self::OwnedFixture(expected)
                if hwnd != expected
                    || process
                        != unsafe { windows::Win32::System::Threading::GetCurrentProcessId() } =>
            {
                return None;
            }
            _ => {}
        }
        let creation_time = handle.creation_time()?;
        let rect = client_rect(hwnd)?;
        let monitor = unsafe { MonitorFromRect(&RECT::from(rect), MONITOR_DEFAULTTONULL) };
        if !monitor_rect(monitor)?.contains(rect) {
            return None;
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let confirmed_thread =
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut confirmed_process)) };
        if dpi == 0 || (confirmed_process, confirmed_thread) != (process, thread) {
            return None;
        }
        Some(Target {
            hwnd,
            thread,
            process,
            creation_time,
            rect,
            dpi,
            monitor,
        })
    }
}

unsafe extern "system" fn collect_windows(hwnd: HWND, context: LPARAM) -> BOOL {
    // EnumWindows is synchronous and supplies the live list passed by find().
    let windows = unsafe { &mut *(context.0 as *mut Vec<HWND>) };
    windows.push(hwnd);
    BOOL(1)
}

fn is_client_class(hwnd: HWND) -> bool {
    let mut name = [0_u16; 32];
    let len = unsafe { GetClassNameW(hwnd, &mut name) };
    len > 0
        && name[..len as usize]
            .iter()
            .copied()
            .eq("RCLIENT".encode_utf16())
}

fn is_client_process(handle: &ProcessHandle) -> bool {
    let mut path = [0_u16; 32_768];
    let mut length = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .is_err()
    {
        return false;
    }
    let image = OsString::from_wide(&path[..length as usize]);
    Path::new(&image)
        .file_name()
        .is_some_and(|filename| filename.eq_ignore_ascii_case("LeagueClientUx.exe"))
}

struct ProcessHandle(HANDLE);

impl ProcessHandle {
    fn creation_time(&self) -> Option<u64> {
        let (mut creation, mut exit, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe { GetProcessTimes(self.0, &mut creation, &mut exit, &mut kernel, &mut user) }
            .ok()?;
        Some((u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime))
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn client_rect(hwnd: HWND) -> Option<PhysicalRect> {
    let mut client = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        GetClientRect(hwnd, &mut client).ok()?;
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return None;
        }
    }
    let (width, height) = PhysicalRect::from(client).dimensions()?;
    supported_pixels(width, height)?;
    PhysicalRect::from_origin_size(origin.x, origin.y, width as i32, height as i32)
}

pub(super) fn monitor_rect(monitor: HMONITOR) -> Option<PhysicalRect> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then(|| info.rcMonitor.into())
}

fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
}

fn cloaked(hwnd: HWND) -> Option<bool> {
    let mut status = 0_u32;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut status as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    }
    .ok()?;
    Some(status != 0)
}

pub(super) fn is_uncovered(target: Target) -> bool {
    // Use the Z-order, not just hit-testing: a transparent input overlay
    // can still contribute pixels to a desktop BitBlt.
    let mut current = unsafe { GetTopWindow(None) };
    for _ in 0..2048 {
        let Ok(hwnd) = current else {
            return false;
        };
        if hwnd == target.hwnd {
            return true;
        }
        if visible(hwnd) && cloaked(hwnd) != Some(true) {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err()
                || target.rect.overlaps(rect.into())
            {
                return false;
            }
        }
        current = unsafe { GetWindow(hwnd, GW_HWNDNEXT) };
    }
    false
}
