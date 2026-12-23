use super::{Activation, ActivationDecision};
use lol_auto_queue::engine::State;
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
