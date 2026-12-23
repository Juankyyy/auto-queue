use super::{Activation, ActivationDecision};
use lol_auto_queue::engine::State;
use std::time::{Duration, Instant};

#[test]
fn waits_until_the_window_is_confirmed_hidden() {
    let start = Instant::now();
    let mut activation = Activation::default();
    activation.request(start);
    assert_eq!(activation.decide(start, false), ActivationDecision::Wait);
    assert!(activation.pending());
    assert_eq!(
        activation.decide(start + Duration::from_millis(100), true),
        ActivationDecision::Start
    );
    assert!(activation.pending());
    assert_eq!(
        activation.decide(start + Duration::from_millis(200), true),
        ActivationDecision::Wait
    );
    activation.request(start + Duration::from_millis(200));
    assert!(activation.pending());
    activation.confirm(State::Inactive);
    assert!(activation.pending());
    activation.confirm(State::Searching);
    assert!(!activation.pending());
}

#[test]
fn cancellation_and_failed_minimization_do_not_start() {
    let start = Instant::now();
    let mut activation = Activation::default();
    activation.request(start);
    activation.cancel();
    assert_eq!(activation.decide(start, true), ActivationDecision::Wait);
    activation.request(start);
    activation.request(start + Duration::from_secs(2));
    assert_eq!(
        activation.decide(start + Duration::from_secs(3), false),
        ActivationDecision::MinimizeFailed
    );
    assert!(!activation.pending());
    assert_eq!(
        activation.decide(start + Duration::from_secs(4), true),
        ActivationDecision::Wait
    );
}

#[test]
fn showing_cancels_only_before_start_and_start_timeout_cancels() {
    let start = Instant::now();
    let mut activation = Activation::default();
    activation.request(start);
    activation.cancel_waiting();
    assert!(!activation.pending());
    assert_eq!(activation.decide(start, true), ActivationDecision::Wait);

    activation.request(start);
    assert_eq!(activation.decide(start, true), ActivationDecision::Start);
    activation.cancel_waiting();
    assert!(activation.pending());
    assert_eq!(
        activation.decide(start + Duration::from_secs(3), false),
        ActivationDecision::StartFailed
    );
    assert!(!activation.pending());
}
