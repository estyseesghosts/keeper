use super::{Finished, StatusLedger};

#[test]
fn an_older_message_may_be_cleared() {
    let mut ledger = StatusLedger::default();
    ledger.message_shown();
    ledger.submitted(1);
    assert_eq!(
        ledger.finished(&1),
        Some(Finished {
            has_newer_message: false
        })
    );
}

#[test]
fn a_newer_message_survives_an_earlier_operation() {
    let mut ledger = StatusLedger::default();
    ledger.submitted(1);
    ledger.submitted(2);
    ledger.message_shown();
    assert_eq!(
        ledger.finished(&1),
        Some(Finished {
            has_newer_message: true
        })
    );
}

#[test]
fn unknown_and_repeated_operations_are_ignored() {
    let mut ledger = StatusLedger::default();
    assert_eq!(ledger.finished(&1), None);
    ledger.submitted(1);
    ledger.finished(&1);
    assert_eq!(ledger.finished(&1), None);
}
