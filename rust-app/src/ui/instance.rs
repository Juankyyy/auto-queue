use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use fastframe_shell::Waker;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::PCWSTR;

pub struct Instance {
    stop: OwnedHandle,
    listener: Option<JoinHandle<()>>,
    requests: mpsc::Receiver<()>,
    // Keep the name reserved even if the listener ends before the app does.
    _show: OwnedHandle,
}

impl Instance {
    /// True ownership is determined atomically before opening the tray or window.
    /// An auto-reset event also retains a show request sent before the listener starts.
    pub fn start(name: PCWSTR, waker: Waker) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let (show, existing) = create_event(name)?;
        if existing {
            // SAFETY: `show` refers to the existing named event and is still open.
            unsafe { SetEvent(handle(&show)) }?;
            return Ok(None);
        }

        let (stop, _) = create_event(PCWSTR::null())?;
        let listener_stop = stop.try_clone()?;
        let listener_show = show.try_clone()?;
        let (send, receive) = mpsc::channel();
        let listener = thread::Builder::new()
            .name("probe-instance".into())
            .spawn(move || {
                let events = [handle(&listener_stop), handle(&listener_show)];
                // SAFETY: The two event handles stay open for the duration of the wait.
                while unsafe { WaitForMultipleObjects(&events, false, INFINITE) }.0
                    == WAIT_OBJECT_0.0 + 1
                {
                    if send.send(()).is_err() {
                        break;
                    }
                    waker.wake();
                }
            })?;
        Ok(Some(Self {
            stop,
            listener: Some(listener),
            requests: receive,
            _show: show,
        }))
    }

    pub fn take_show_request(&self) -> bool {
        self.requests.try_iter().count() != 0
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: The private stop event remains open until after the listener joins.
        let _ = unsafe { SetEvent(handle(&self.stop)) };
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

fn create_event(name: PCWSTR) -> windows::core::Result<(OwnedHandle, bool)> {
    // SAFETY: Names passed here are static, NUL-terminated strings or null.
    // Successful creation returns an owned handle. Read the creation status immediately.
    unsafe {
        let event = CreateEventW(None, false, false, name)?;
        let existing = GetLastError() == ERROR_ALREADY_EXISTS;
        Ok((OwnedHandle::from_raw_handle(event.0), existing))
    }
}

fn handle(event: &OwnedHandle) -> HANDLE {
    HANDLE(event.as_raw_handle())
}
