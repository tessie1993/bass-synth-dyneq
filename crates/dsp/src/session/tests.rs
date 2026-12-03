use super::*;

#[test]
fn empty_session_is_idle() {
    let s = Session::new(48_000.0);
    assert!(!s.engaged());
}
