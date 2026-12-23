use std::{
    io,
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

use fastframe_shell::Waker;
use lol_auto_queue::data::{Settings, Store};

pub struct Writer {
    send: Option<Sender<Settings>>,
    errors: Receiver<io::Error>,
    worker: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start(store: Store, waker: Waker) -> io::Result<Self> {
        let (send, changes) = mpsc::channel();
        let (report, errors) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("queue-settings".into())
            .spawn(move || {
                while let Ok(settings) = changes.recv() {
                    let latest = changes.try_iter().last().unwrap_or(settings);
                    if let Err(error) = store.save_settings(&latest)
                        && report.send(error).is_ok()
                    {
                        waker.wake();
                    }
                }
            })?;
        Ok(Self {
            send: Some(send),
            errors,
            worker: Some(worker),
        })
    }

    pub fn save(&self, settings: Settings) -> bool {
        self.send
            .as_ref()
            .is_some_and(|send| send.send(settings).is_ok())
    }

    pub fn errors(&self) -> impl Iterator<Item = io::Error> + '_ {
        self.errors.try_iter()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.send.take();
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            eprintln!("Settings worker stopped unexpectedly.");
        }
        for error in self.errors() {
            eprintln!("Unable to save settings: {error}");
        }
    }
}
