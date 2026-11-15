//! Device-free unit test for the arena's per-frame uniform write record.

/// The per-frame uniform write record is what a bulk copy needs to fill a gap.
///
/// Device-free: a slot reports its bytes only for the frame that wrote it, and
/// `begin_frame` clears the record so a later frame cannot mistake an older
/// slot for its own.
#[test]
fn uniform_writes_are_frame_scoped() {
    let mut writes = super::UniformWrites::default();
    writes.note(0, &[7; 80]);
    writes.note(2, &[9; 80]);
    assert_eq!(writes.get(0), Some(&[7_u8; 80][..]));
    assert_eq!(writes.get(1), None);
    assert_eq!(writes.get(2), Some(&[9_u8; 80][..]));
    assert_eq!(writes.get(3), None);

    writes.begin_frame();
    assert_eq!(writes.get(0), None);
    assert_eq!(writes.get(2), None);

    // A second write to the same slot in one frame keeps the last bytes, which
    // matches the last-write-wins behaviour of the upload itself.
    writes.note(1, &[1; 80]);
    writes.note(1, &[2; 80]);
    assert_eq!(writes.get(1), Some(&[2_u8; 80][..]));
}
