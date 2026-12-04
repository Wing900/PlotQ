//! Device-free transaction state regressions.

use super::*;

fn token(raw: u64) -> FrameToken {
    FrameToken::new(raw)
}

#[test]
fn same_token_flush_is_idempotent() {
    let mut transaction = Transaction::default();
    transaction.begin(token(11));

    assert!(transaction.mark_flushed(token(11)));
    assert!(transaction.accepts(token(11)));
    assert!(!transaction.mark_flushed(token(11)));
    assert!(transaction.close(token(11)));
    assert!(!transaction.close(token(11)));
    assert!(!transaction.accepts(token(11)));
}

#[test]
fn mismatched_close_leaves_an_open_transaction_intact() {
    let mut transaction = Transaction::default();
    transaction.begin(token(21));

    assert!(!transaction.close(token(20)));
    assert!(transaction.accepts(token(21)));
    assert!(transaction.is_open());
    assert!(transaction.mark_flushed(token(21)));
    assert!(!transaction.close(token(20)));
    assert!(transaction.accepts(token(21)));
}

#[test]
fn new_begin_rejects_the_previous_token() {
    let mut transaction = Transaction::default();
    transaction.begin(token(31));
    transaction.begin(token(32));

    assert!(!transaction.accepts(token(31)));
    assert!(!transaction.close(token(31)));
    assert!(transaction.is_open());
    assert!(transaction.accepts(token(32)));
}
