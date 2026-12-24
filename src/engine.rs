//! Window-independent session worker and state transitions.

use std::{
    io,
    panic::{self, AssertUnwindSafe},
    sync::{
        Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::data::Settings;

#[cfg(windows)]
mod desktop;
#[cfg(test)]
mod tests;

const POLL: Duration = Duration::from_millis(500);
const COOLDOWN: Duration = Duration::from_secs(6);
const CALIBRATION: Duration = Duration::from_secs(3);
const DIAGNOSTIC_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Inactive,
    Searching,
    WaitingToClick,
    Cooldown,
    Calibrating { ends_at: Instant },
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Activate,
    Deactivate,
    Calibrate,
    SetSettings(Settings),
}

#[derive(Debug)]
pub enum Event {
    StateChanged(State),
    ClickSent,
    ClickSkipped,
    EmergencyStop,
    ClientUnavailable,
    ClientAvailable,
    ClientClosed,
    WaitingForPrompt,
    CalibrationSaved,
    CalibrationFailed(CalibrationFailure),
    Diagnostic(String),
    WorkerStopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalibrationFailure {
    ClientUnavailable,
    ButtonNotFound,
    Capture(String),
    Template(String),
    Safety(String),
}

/// Dropping the session stops and joins its worker. The wake callback should
/// only notify the consumer; it runs on the worker.
pub struct Session {
    commands: Sender<Message>,
    events: Receiver<Event>,
    gate: Gate,
    worker: Option<JoinHandle<()>>,
}

impl Session {
    #[cfg(windows)]
    pub fn start(
        store: crate::data::Store,
        settings: Settings,
        wake: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        Self::spawn(settings, wake, move || desktop::WindowsBackend::new(store))
    }

    fn spawn<B: Backend + 'static>(
        settings: Settings,
        wake: impl Fn() + Send + 'static,
        backend: impl FnOnce() -> (B, Option<String>) + Send + 'static,
    ) -> io::Result<Self> {
        let (commands, requests) = mpsc::channel();
        let (sender, events) = mpsc::channel();
        let gate = Gate::default();
        let worker_gate = gate.clone();
        let worker = thread::Builder::new()
            .name("queue-engine".into())
            .spawn(move || {
                let emit = |event| {
                    if sender.send(event).is_ok() {
                        wake();
                    }
                };
                let result = panic::catch_unwind(AssertUnwindSafe(|| {
                    let (backend, diagnostic) = backend();
                    emit(Event::StateChanged(State::Inactive));
                    if let Some(message) = diagnostic {
                        emit(Event::Diagnostic(message));
                    }
                    run(backend, settings, requests, &worker_gate, emit);
                }));
                if let Err(payload) = result {
                    emit(Event::WorkerStopped);
                    panic::resume_unwind(payload);
                }
            })?;
        Ok(Self {
            commands,
            events,
            gate,
            worker: Some(worker),
        })
    }

    /// Returns false if the worker has already stopped.
    pub fn send(&self, command: Command) -> bool {
        self.enqueue(Some(command))
    }

    pub fn events(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }

    pub fn shutdown(mut self) -> thread::Result<()> {
        self.stop()
    }

    fn enqueue(&self, command: Option<Command>) -> bool {
        let Ok(mut epoch) = self.gate.lock() else {
            return false;
        };
        if matches!(
            command,
            None | Some(Command::Deactivate | Command::Calibrate)
        ) {
            *epoch += 1;
        }
        self.commands
            .send(Message {
                command,
                epoch: *epoch,
            })
            .is_ok()
    }

    fn stop(&mut self) -> thread::Result<()> {
        if let Some(worker) = self.worker.take() {
            self.enqueue(None);
            return worker.join();
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

type Gate = std::sync::Arc<Mutex<u64>>;

struct Message {
    command: Option<Command>,
    epoch: u64,
}

fn run<B: Backend>(
    backend: B,
    settings: Settings,
    requests: Receiver<Message>,
    gate: &Gate,
    emit: impl Fn(Event),
) {
    let mut engine = Engine::new(backend, settings);
    loop {
        let message = match engine.next_check() {
            Some(at) => requests.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Message {
                command: Some(command),
                epoch,
            }) => {
                engine.command(command, epoch, Instant::now(), &emit);
            }
            Err(RecvTimeoutError::Timeout) => engine.tick(&Instant::now, gate, &emit),
            Ok(Message { command: None, .. }) | Err(RecvTimeoutError::Disconnected) => {
                engine.transition(Phase::Inactive, &emit);
                break;
            }
        }
    }
}

enum Observation<T> {
    Unavailable,
    Clear,
    Prompt { target: T, center: [u32; 2] },
}

enum Click {
    Sent,
    Skipped,
    EmergencyStop,
}

trait Backend {
    type Target: Copy;
    type Calibration;

    fn emergency_stop(&self) -> Result<bool, String>;
    fn client_present(&self) -> Result<bool, String>;
    fn observe(&mut self, threshold: f32) -> Result<Observation<Self::Target>, String>;
    fn same_target(&self, old: Self::Target, new: Self::Target) -> bool;
    fn click(&mut self, target: Self::Target, center: [u32; 2]) -> Result<Click, String>;
    fn prepare_calibration(&mut self) -> Result<Self::Calibration, CalibrationFailure>;
    fn publish_calibration(&mut self, calibration: Self::Calibration) -> Result<(), String>;
    fn release_resources(&mut self);
}

#[derive(Clone, Copy)]
enum Phase<T> {
    Inactive,
    Searching,
    Waiting { target: T, until: Instant },
    Cooldown(Instant),
    Calibrating(Instant),
}

impl<T> Phase<T> {
    fn state(&self) -> State {
        match *self {
            Self::Inactive => State::Inactive,
            Self::Searching => State::Searching,
            Self::Waiting { .. } => State::WaitingToClick,
            Self::Cooldown(_) => State::Cooldown,
            Self::Calibrating(ends_at) => State::Calibrating { ends_at },
        }
    }
}

struct Engine<B: Backend> {
    backend: B,
    settings: Settings,
    phase: Phase<B::Target>,
    check_at: Option<Instant>,
    epoch: u64,
    // Only a usable frame without the prompt clears a previously attempted click.
    attempted_threshold: Option<f32>,
    last_diagnostic: Option<Instant>,
    client_unavailable: bool,
    reported_waiting: bool,
}

impl<B: Backend> Engine<B> {
    fn new(backend: B, settings: Settings) -> Self {
        Self {
            backend,
            settings: settings.normalized(),
            phase: Phase::Inactive,
            check_at: None,
            epoch: 0,
            attempted_threshold: None,
            last_diagnostic: None,
            client_unavailable: false,
            reported_waiting: false,
        }
    }

    fn next_check(&self) -> Option<Instant> {
        let check = self.check_at?;
        match self.phase {
            Phase::Waiting { until, .. } | Phase::Cooldown(until) | Phase::Calibrating(until) => {
                Some(check.min(until))
            }
            _ => Some(check),
        }
    }

    fn command(&mut self, command: Command, epoch: u64, now: Instant, emit: &impl Fn(Event)) {
        self.epoch = epoch;
        match command {
            Command::Activate if matches!(self.phase, Phase::Inactive) => {
                self.check_at = Some(now);
                self.client_unavailable = false;
                self.reported_waiting = false;
                self.transition(Phase::Searching, emit);
            }
            Command::Deactivate => self.transition(Phase::Inactive, emit),
            Command::Calibrate if !matches!(self.phase, Phase::Calibrating(_)) => {
                self.check_at = Some(now);
                self.transition(Phase::Calibrating(now + CALIBRATION), emit);
            }
            Command::SetSettings(settings) => self.settings = settings.normalized(),
            _ => {}
        }
    }

    fn transition(&mut self, phase: Phase<B::Target>, emit: &impl Fn(Event)) {
        let previous = self.phase.state();
        self.phase = phase;
        let state = phase.state();
        if state == State::Inactive {
            self.check_at = None;
            if previous != State::Inactive {
                self.backend.release_resources();
            }
        }
        if state != previous {
            emit(Event::StateChanged(state));
        }
    }

    fn tick(&mut self, clock: &impl Fn() -> Instant, gate: &Gate, emit: &impl Fn(Event)) {
        let now = clock();
        self.check_at = Some(now + POLL);
        if !self.current(gate) {
            return;
        }
        match self.backend.emergency_stop() {
            Ok(true) => {
                self.emergency_stop(emit);
                return;
            }
            Err(error) => {
                self.diagnose(error.clone(), now, emit);
                match self.phase {
                    Phase::Waiting { .. } => self.skip(emit),
                    Phase::Calibrating(_) => {
                        self.transition(Phase::Inactive, emit);
                        emit(Event::CalibrationFailed(CalibrationFailure::Safety(error)));
                    }
                    Phase::Cooldown(until) if now >= until => {
                        self.transition(Phase::Searching, emit)
                    }
                    _ => {}
                }
                return;
            }
            Ok(false) => {}
        }

        if !matches!(self.phase, Phase::Calibrating(_)) {
            match self.backend.client_present() {
                Ok(true) => {}
                Ok(false) => {
                    self.transition(Phase::Inactive, emit);
                    emit(Event::ClientClosed);
                    return;
                }
                Err(error) => {
                    self.diagnose(error, now, emit);
                    if matches!(self.phase, Phase::Waiting { .. }) {
                        self.skip(emit);
                    }
                    return;
                }
            }
        }

        match self.phase {
            Phase::Searching => self.search(clock, emit),
            Phase::Waiting { target, until } if now >= until => {
                self.revalidate(target, clock, gate, emit)
            }
            Phase::Cooldown(until) if now >= until => {
                self.transition(Phase::Searching, emit);
                self.search(clock, emit);
            }
            Phase::Calibrating(until) if now >= until => self.calibrate(gate, emit),
            _ => {}
        }
    }

    fn current(&self, gate: &Gate) -> bool {
        *gate.lock().expect("engine gate poisoned") == self.epoch
    }

    fn search(&mut self, clock: &impl Fn() -> Instant, emit: &impl Fn(Event)) {
        let threshold = self.settings.threshold as f32;
        let used_threshold = self
            .attempted_threshold
            .map_or(threshold, |old| threshold.min(old));
        let observation = self.backend.observe(used_threshold);
        match &observation {
            Ok(Observation::Unavailable) if !self.client_unavailable => {
                self.client_unavailable = true;
                emit(Event::ClientUnavailable);
            }
            Ok(Observation::Clear | Observation::Prompt { .. }) if self.client_unavailable => {
                self.client_unavailable = false;
                emit(Event::ClientAvailable);
            }
            _ => {}
        }
        match observation {
            Ok(Observation::Clear) => {
                self.attempted_threshold = None;
                if !self.reported_waiting {
                    self.reported_waiting = true;
                    emit(Event::WaitingForPrompt);
                }
            }
            Ok(Observation::Prompt { target, .. }) if self.attempted_threshold.is_none() => {
                let until = clock() + Duration::from_secs_f64(self.settings.delay);
                self.transition(Phase::Waiting { target, until }, emit);
            }
            Err(error) => self.diagnose(error, clock(), emit),
            _ => {}
        }
        self.check_at = Some(clock() + POLL);
    }

    fn revalidate(
        &mut self,
        original: B::Target,
        clock: &impl Fn() -> Instant,
        gate: &Gate,
        emit: &impl Fn(Event),
    ) {
        let threshold = self.settings.threshold as f32;
        let (target, center) = match self.backend.observe(threshold) {
            Ok(Observation::Prompt { target, center })
                if self.backend.same_target(original, target) =>
            {
                (target, center)
            }
            Err(error) => {
                self.diagnose(error, clock(), emit);
                self.skip(emit);
                return;
            }
            _ => {
                self.skip(emit);
                return;
            }
        };
        let result = {
            // Serialize only the final dispatch and invalidation; capture and vision
            // must never hold up a cancellation request.
            let epoch = gate.lock().expect("engine gate poisoned");
            if *epoch != self.epoch {
                return;
            }
            self.backend.click(target, center)
        };
        self.attempted_threshold = Some(threshold);
        match result {
            Ok(Click::Sent) => {
                let next = if self.settings.auto_deactivate {
                    Phase::Inactive
                } else {
                    Phase::Cooldown(clock() + COOLDOWN)
                };
                self.transition(next, emit);
                emit(Event::ClickSent);
            }
            Ok(Click::EmergencyStop) => self.emergency_stop(emit),
            Ok(Click::Skipped) => self.skip(emit),
            Err(error) => {
                self.diagnose(error, clock(), emit);
                self.skip(emit);
            }
        }
    }

    fn calibrate(&mut self, gate: &Gate, emit: &impl Fn(Event)) {
        let prepared = self.backend.prepare_calibration();
        let result = {
            // Cancellation can win during capture, encoding and temporary-file
            // writes. The final rename is the commit point, like input dispatch.
            let epoch = gate.lock().expect("engine gate poisoned");
            if *epoch != self.epoch {
                return;
            }
            match prepared {
                Ok(calibration) => self
                    .backend
                    .publish_calibration(calibration)
                    .map_err(CalibrationFailure::Template),
                Err(error) => Err(error),
            }
        };
        self.transition(Phase::Inactive, emit);
        match result {
            Ok(()) => emit(Event::CalibrationSaved),
            Err(error) => emit(Event::CalibrationFailed(error)),
        }
    }

    fn diagnose(&mut self, error: String, now: Instant, emit: &impl Fn(Event)) {
        if self
            .last_diagnostic
            .is_none_or(|last| now - last >= DIAGNOSTIC_INTERVAL)
        {
            self.last_diagnostic = Some(now);
            emit(Event::Diagnostic(error));
        }
    }

    fn skip(&mut self, emit: &impl Fn(Event)) {
        self.transition(Phase::Searching, emit);
        emit(Event::ClickSkipped);
    }

    fn emergency_stop(&mut self, emit: &impl Fn(Event)) {
        self.transition(Phase::Inactive, emit);
        emit(Event::EmergencyStop);
    }
}
