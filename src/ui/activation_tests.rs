use super::{Activation, ActivationDecision, ClientStatus};
use lol_auto_queue::engine::{Event, State};
use std::time::{Duration, Instant};

#[test]
fn starts_without_waiting_for_the_window_to_minimize() {
    let start = Instant::now();
    let mut activation = Activation::default();
    activation.request();
    assert_eq!(activation.decide(start), ActivationDecision::Start);
    assert!(activation.pending());
    assert_eq!(
        activation.decide(start + Duration::from_millis(200)),
        ActivationDecision::Wait
    );
    activation.request();
    assert!(activation.pending());
    activation.confirm(State::Inactive);
    assert!(activation.pending());
    activation.confirm(State::Searching);
    assert!(!activation.pending());
}

#[test]
fn cancellation_before_start_does_not_start() {
    let start = Instant::now();
    let mut activation = Activation::default();
    activation.request();
    activation.cancel();
    assert_eq!(activation.decide(start), ActivationDecision::Wait);
    assert!(!activation.pending());
}

#[test]
fn start_timeout_cancels() {
    let start = Instant::now();
    let mut activation = Activation::default();
    activation.request();
    assert_eq!(activation.decide(start), ActivationDecision::Start);
    assert!(activation.pending());
    assert_eq!(
        activation.decide(start + Duration::from_secs(3)),
        ActivationDecision::StartFailed
    );
    assert!(!activation.pending());
}

#[test]
fn client_status_tracks_engine_events_and_clears_on_stop() {
    use ClientStatus::{Available, Closed, Unavailable, Unknown};

    assert_eq!(
        Unknown.after(&Event::StateChanged(State::Searching)),
        Unknown
    );
    assert_eq!(Unknown.after(&Event::WaitingForPrompt), Available);
    assert_eq!(Available.after(&Event::ClientUnavailable), Unavailable);
    assert_eq!(Unavailable.after(&Event::ClientAvailable), Available);
    assert_eq!(
        Unavailable.after(&Event::StateChanged(State::WaitingToClick)),
        Available
    );
    assert_eq!(
        Available.after(&Event::StateChanged(State::Inactive)),
        Unknown
    );
    assert_eq!(Unavailable.after(&Event::WorkerStopped), Unknown);
    assert_eq!(Unknown.after(&Event::ClientClosed), Closed);
    assert_eq!(Closed.after(&Event::StateChanged(State::Inactive)), Unknown);
}
