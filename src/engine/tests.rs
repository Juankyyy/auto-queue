use std::{cell::RefCell, collections::VecDeque};

use super::*;

#[derive(Default)]
struct Fake {
    observations: VecDeque<Observation<(u8, u8)>>,
    clicks: Vec<((u8, u8), [u32; 2])>,
    click: Option<Click>,
    panic_on_click: bool,
    emergency: bool,
    emergency_error: bool,
    client_closed: bool,
    cancel_on_observe: Option<Gate>,
    cancel_during_preparation: Option<Gate>,
    images: usize,
    saves: usize,
    save_fails: bool,
    calibration_failure: Option<CalibrationFailure>,
    releases: usize,
}

impl Backend for Fake {
    type Target = (u8, u8);
    type Calibration = ();

    fn emergency_stop(&self) -> Result<bool, String> {
        if self.emergency_error {
            Err("safety check failed".into())
        } else {
            Ok(self.emergency)
        }
    }

    fn observe(&mut self, _threshold: f32) -> Result<Observation<Self::Target>, String> {
        if let Some(gate) = self.cancel_on_observe.take() {
            *gate.lock().unwrap() += 1;
        }
        Ok(self
            .observations
            .pop_front()
            .unwrap_or(Observation::Unavailable))
    }

    fn same_target(&self, old: Self::Target, new: Self::Target) -> bool {
        old.0 == new.0
    }

    fn click(&mut self, target: Self::Target, center: [u32; 2]) -> Result<Click, String> {
        assert!(!self.panic_on_click, "test click backend failure");
        self.clicks.push((target, center));
        Ok(self.click.take().unwrap_or(Click::Sent))
    }

    fn prepare_calibration(&mut self) -> Result<Self::Calibration, CalibrationFailure> {
        self.images += 1;
        if let Some(gate) = self.cancel_during_preparation.take() {
            *gate.lock().unwrap() += 1;
        }
        if let Some(failure) = self.calibration_failure.take() {
            return Err(failure);
        }
        Ok(())
    }

    fn publish_calibration(&mut self, (): Self::Calibration) -> Result<(), String> {
        if self.save_fails {
            return Err("save failed".into());
        }
        self.saves += 1;
        Ok(())
    }

    fn client_present(&self) -> Result<bool, String> {
        Ok(!self.client_closed)
    }

    fn release_resources(&mut self) {
        self.releases += 1;
    }
}

struct Harness {
    engine: Engine<Fake>,
    events: RefCell<Vec<Event>>,
    gate: Gate,
    start: Instant,
}

impl Harness {
    fn new(
        continuous: bool,
        observations: impl IntoIterator<Item = Observation<(u8, u8)>>,
    ) -> Self {
        Self {
            engine: Engine::new(
                Fake {
                    observations: observations.into_iter().collect(),
                    ..Fake::default()
                },
                Settings {
                    auto_deactivate: !continuous,
                    ..Settings::default()
                },
            ),
            events: RefCell::default(),
            gate: Gate::default(),
            start: Instant::now(),
        }
    }

    fn command(&mut self, command: Command, ms: u64) {
        let mut epoch = self.gate.lock().unwrap();
        if matches!(command, Command::Deactivate | Command::Calibrate) {
            *epoch += 1;
        }
        self.engine.command(
            command,
            *epoch,
            self.start + Duration::from_millis(ms),
            &|event| {
                self.events.borrow_mut().push(event);
            },
        );
    }

    fn run_through(&mut self, ms: u64) {
        let end = self.start + Duration::from_millis(ms);
        while let Some(now) = self.engine.next_check().filter(|&at| at <= end) {
            self.engine.tick(&|| now, &self.gate, &|event| {
                self.events.borrow_mut().push(event)
            });
        }
    }
}

fn prompt(window: u8, snapshot: u8) -> Observation<(u8, u8)> {
    Observation::Prompt {
        target: (window, snapshot),
        center: [u32::from(snapshot), 7],
    }
}

#[test]
fn closed_client_stops_immediately_on_activation() {
    let mut h = Harness::new(true, []);
    h.engine.backend.client_closed = true;
    h.command(Command::Activate, 0);
    h.run_through(0);
    assert_eq!(h.engine.phase.state(), State::Inactive);
    assert!(h.engine.next_check().is_none());
    assert!(
        h.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::ClientClosed))
    );
}

#[test]
fn closed_client_stops_the_bot_and_cancels_a_pending_click() {
    let mut h = Harness::new(true, [prompt(1, 1), prompt(1, 2)]);
    h.command(Command::Activate, 0);
    h.run_through(0);
    assert_eq!(h.engine.phase.state(), State::WaitingToClick);
    h.engine.backend.client_closed = true;
    h.run_through(500);
    assert_eq!(h.engine.phase.state(), State::Inactive);
    assert!(h.engine.backend.clicks.is_empty());
    assert!(
        h.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::ClientClosed))
    );
}

#[test]
fn inactive_transition_releases_resources_once_per_active_session() {
    let mut h = Harness::new(true, []);
    h.command(Command::Deactivate, 0);
    assert_eq!(h.engine.backend.releases, 0);
    h.command(Command::Activate, 1);
    h.command(Command::Deactivate, 2);
    h.command(Command::Deactivate, 3);
    assert_eq!(h.engine.backend.releases, 1);
    h.command(Command::Calibrate, 4);
    h.command(Command::Deactivate, 5);
    assert_eq!(h.engine.backend.releases, 2);
}

#[test]
fn a_panicking_worker_wakes_the_consumer_and_can_be_joined() {
    let (wake, woken) = mpsc::channel();
    let session = Session::spawn(
        Settings {
            delay: 0.1,
            ..Settings::default()
        },
        move || {
            let _ = wake.send(());
        },
        || {
            (
                Fake {
                    observations: [prompt(1, 1), prompt(1, 2)].into(),
                    panic_on_click: true,
                    ..Fake::default()
                },
                None,
            )
        },
    )
    .unwrap();
    assert!(session.send(Command::Activate));
    loop {
        woken.recv_timeout(Duration::from_secs(3)).unwrap();
        if session
            .events()
            .any(|event| matches!(event, Event::WorkerStopped))
        {
            break;
        }
    }
    assert!(!session.send(Command::Deactivate));
    assert!(session.shutdown().is_err());
}

#[test]
fn starts_inactive_and_clicks_only_a_fresh_snapshot_after_delay() {
    let mut h = Harness::new(false, [prompt(1, 1), prompt(1, 2)]);
    h.run_through(999);
    assert_eq!(h.engine.backend.observations.len(), 2);
    h.command(Command::Activate, 1000);
    h.run_through(1000);
    h.command(Command::Activate, 1100);
    h.run_through(1499);
    assert!(h.engine.backend.clicks.is_empty());
    h.run_through(1500);
    assert_eq!(h.engine.backend.clicks, [((1, 2), [2, 7])]);
    assert_eq!(h.engine.phase.state(), State::Inactive);
    assert!(
        h.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::ClickSent))
    );
}

#[test]
fn unavailable_client_is_reported_once_and_recovery_is_reported() {
    let mut h = Harness::new(
        false,
        [
            Observation::Unavailable,
            Observation::Unavailable,
            Observation::Clear,
            Observation::Unavailable,
            prompt(1, 1),
            prompt(1, 2),
        ],
    );
    h.command(Command::Activate, 0);
    h.run_through(500);
    assert_eq!(
        h.events
            .borrow()
            .iter()
            .filter(|event| matches!(event, Event::ClientUnavailable))
            .count(),
        1
    );
    h.run_through(2500);
    let events = h.events.borrow();
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Event::ClientUnavailable))
            .count(),
        2
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Event::ClientAvailable))
            .count(),
        2
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Event::WaitingForPrompt))
            .count(),
        1
    );
    assert_eq!(h.engine.backend.clicks, [((1, 2), [2, 7])]);
}

#[test]
fn expired_prompt_after_activation_never_sends_a_click() {
    let mut h = Harness::new(false, [prompt(1, 1), Observation::Clear]);
    h.command(Command::Activate, 0);
    h.run_through(500);
    assert!(h.engine.backend.clicks.is_empty());
    assert!(
        h.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::ClickSkipped))
    );
}

#[test]
fn activation_reports_an_unavailable_client_again_after_restart() {
    let mut h = Harness::new(false, [Observation::Unavailable, Observation::Unavailable]);
    h.command(Command::Activate, 0);
    h.run_through(0);
    h.command(Command::Deactivate, 1);
    h.command(Command::Activate, 2);
    h.run_through(2);
    assert_eq!(
        h.events
            .borrow()
            .iter()
            .filter(|event| matches!(event, Event::ClientUnavailable))
            .count(),
        2
    );
    assert!(h.engine.backend.clicks.is_empty());
}

#[test]
fn waiting_for_prompt_is_once_per_activation_and_only_after_a_clear_frame() {
    let mut h = Harness::new(
        false,
        [
            Observation::Clear,
            Observation::Clear,
            Observation::Clear,
            Observation::Clear,
        ],
    );
    h.command(Command::Activate, 0);
    h.run_through(1000);
    assert_eq!(
        h.events
            .borrow()
            .iter()
            .filter(|event| matches!(event, Event::WaitingForPrompt))
            .count(),
        1
    );
    h.command(Command::Deactivate, 1001);
    h.command(Command::Activate, 1002);
    h.run_through(1002);
    assert_eq!(
        h.events
            .borrow()
            .iter()
            .filter(|event| matches!(event, Event::WaitingForPrompt))
            .count(),
        2
    );
    let mut prompt_first = Harness::new(false, [prompt(1, 1)]);
    prompt_first.command(Command::Activate, 0);
    prompt_first.run_through(0);
    assert!(
        !prompt_first
            .events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::WaitingForPrompt))
    );
}

#[test]
fn moved_missing_or_obscured_prompt_is_not_clicked() {
    for fresh in [prompt(2, 2), Observation::Clear, Observation::Unavailable] {
        let mut h = Harness::new(false, [prompt(1, 1), fresh]);
        h.command(Command::Activate, 0);
        h.run_through(500);
        assert!(h.engine.backend.clicks.is_empty());
        assert!(
            h.events
                .borrow()
                .iter()
                .any(|event| matches!(event, Event::ClickSkipped))
        );
    }
}

#[test]
fn cancellation_during_revalidation_and_rapid_reactivation_invalidates_old_result() {
    let mut h = Harness::new(
        false,
        [prompt(1, 1), prompt(1, 2), prompt(1, 3), prompt(1, 4)],
    );
    h.command(Command::Activate, 0);
    h.run_through(0);
    h.engine.backend.cancel_on_observe = Some(h.gate.clone());
    let now = h.start + Duration::from_millis(500);
    h.engine
        .tick(&|| now, &h.gate, &|event| h.events.borrow_mut().push(event));
    assert!(h.engine.backend.clicks.is_empty());
    h.command(Command::Deactivate, 500);
    h.command(Command::Activate, 500);
    h.run_through(999);
    assert!(h.engine.backend.clicks.is_empty());
    h.run_through(1000);
    assert_eq!(h.engine.backend.clicks, [((1, 4), [4, 7])]);
}

#[test]
fn continued_search_requires_a_clear_frame_and_cooldown_is_cancelable() {
    let mut h = Harness::new(
        true,
        [
            prompt(1, 1),
            prompt(1, 2),
            Observation::Unavailable,
            prompt(1, 3),
            Observation::Clear,
            prompt(1, 4),
            prompt(1, 5),
        ],
    );
    h.command(Command::Activate, 0);
    h.run_through(6499);
    assert_eq!(h.engine.phase.state(), State::Cooldown);
    assert_eq!(h.engine.backend.observations.len(), 5);
    h.command(Command::Deactivate, 6499);
    h.run_through(7000);
    h.command(Command::Activate, 7000);
    h.run_through(8499);
    assert_eq!(h.engine.backend.clicks, [((1, 2), [2, 7])]);
    h.run_through(9000);
    assert_eq!(
        h.engine.backend.clicks,
        [((1, 2), [2, 7]), ((1, 5), [5, 7])]
    );
}

#[test]
fn skipped_input_never_reports_success_or_retries_a_persistent_prompt() {
    let mut h = Harness::new(false, [prompt(1, 1), prompt(1, 2), prompt(1, 3)]);
    h.engine.backend.click = Some(Click::Skipped);
    h.command(Command::Activate, 0);
    h.run_through(2000);
    assert_eq!(h.engine.backend.clicks.len(), 1);
    assert!(
        !h.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::ClickSent))
    );
}

#[test]
fn corner_stop_cancels_a_pending_click() {
    let mut h = Harness::new(false, [prompt(1, 1), prompt(1, 2)]);
    h.command(Command::Activate, 0);
    h.run_through(0);
    h.engine.backend.emergency = true;
    h.run_through(500);
    assert_eq!(h.engine.phase.state(), State::Inactive);
    assert!(h.engine.backend.clicks.is_empty());
    assert!(
        h.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::EmergencyStop))
    );
}

#[test]
fn calibration_countdown_cancels_and_only_a_successful_save_is_reported() {
    let mut h = Harness::new(false, []);
    h.command(Command::Calibrate, 0);
    h.run_through(2999);
    h.command(Command::Deactivate, 2999);
    h.run_through(3000);
    assert_eq!(h.engine.backend.images, 0);
    h.engine.backend.save_fails = true;
    h.command(Command::Calibrate, 3000);
    h.run_through(6000);
    assert_eq!(h.engine.backend.saves, 0);
    assert!(h.events.borrow().iter().any(|event| matches!(
        event,
        Event::CalibrationFailed(CalibrationFailure::Template(_))
    )));
    h.engine.backend.save_fails = false;
    h.command(Command::Calibrate, 6000);
    h.run_through(9000);
    assert_eq!(h.engine.backend.saves, 1);
    assert!(
        h.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::CalibrationSaved))
    );
    assert!(h.engine.backend.clicks.is_empty());
}

#[test]
fn calibration_reports_capture_and_detection_failures_without_saving() {
    for failure in [
        CalibrationFailure::ClientUnavailable,
        CalibrationFailure::ButtonNotFound,
        CalibrationFailure::Capture("capture error".into()),
        CalibrationFailure::Template("template error".into()),
    ] {
        let mut h = Harness::new(false, []);
        h.engine.backend.calibration_failure = Some(failure.clone());
        h.command(Command::Calibrate, 0);
        h.run_through(3000);
        assert!(
            h.events.borrow().iter().any(
                |event| matches!(event, Event::CalibrationFailed(actual) if *actual == failure)
            )
        );
        assert_eq!(h.engine.backend.saves, 0);
        assert_eq!(h.engine.phase.state(), State::Inactive);
    }
}

#[test]
fn calibration_reports_a_safety_check_failure_without_saving() {
    let mut h = Harness::new(false, []);
    h.engine.backend.emergency_error = true;
    h.command(Command::Calibrate, 0);
    h.run_through(0);
    assert_eq!(h.engine.phase.state(), State::Inactive);
    assert_eq!(h.engine.backend.images, 0);
    assert_eq!(h.engine.backend.saves, 0);
    assert!(h.events.borrow().iter().any(|event| matches!(
        event,
        Event::CalibrationFailed(CalibrationFailure::Safety(message)) if message == "safety check failed"
    )));
}

#[test]
fn shutdown_wakes_and_joins_an_inactive_worker() {
    let (sender, wake) = mpsc::channel();
    let session = Session::spawn(
        Settings::default(),
        move || sender.send(()).unwrap(),
        || (Fake::default(), None),
    )
    .unwrap();
    wake.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(matches!(
        session.events().next(),
        Some(Event::StateChanged(State::Inactive))
    ));
    session.shutdown().unwrap();
}

#[test]
fn cancellation_while_preparing_calibration_prevents_publication() {
    let mut h = Harness::new(false, []);
    h.command(Command::Calibrate, 0);
    h.engine.backend.cancel_during_preparation = Some(h.gate.clone());
    let now = h.start + CALIBRATION;
    h.engine
        .tick(&|| now, &h.gate, &|event| h.events.borrow_mut().push(event));
    h.command(Command::Deactivate, 3000);
    assert_eq!(h.engine.backend.images, 1);
    assert_eq!(h.engine.backend.saves, 0);
    assert_eq!(h.engine.phase.state(), State::Inactive);
    assert!(!h.events.borrow().iter().any(|event| matches!(
        event,
        Event::CalibrationSaved | Event::CalibrationFailed(_) | Event::Diagnostic(_)
    )));
}
