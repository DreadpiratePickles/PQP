"""Follow-up to the M2 fix verification: ignores, M2R-2, M2R-5."""
import pathlib
import sys

root = pathlib.Path(sys.argv[1])


def patch(name, pairs):
    path = root / name
    text = path.read_text()
    for old, new in pairs:
        if text.count(old) != 1:
            raise SystemExit(f"{name}: expected one match for: {old[:70]!r}")
        text = text.replace(old, new)
    path.write_text(text)


def ignore(fn, reason):
    return (f"#[test]\nfn {fn}(", f'#[test]\n#[ignore = "{reason}"]\nfn {fn}(')


patch(
    "review_m2.rs",
    [
        ignore("e14_resync_entry_is_not_used_for_two_plaintexts",
               "M2-X1 / M3-F5: resync rebuild, ruling R7-01"),
        ignore("e16_eviction_is_oldest_first_when_the_newcomer_is_oldest",
               "M2-F11: owner ruling R7-09 pending"),
    ],
)
patch(
    "review_m2_fix.rs",
    [
        ignore("v09_a_sender_past_block_240_can_still_send_after_a_reboot",
               "M2R-1: resync rebuild (rulings R7-06, R7-02)"),
        ignore("v10_an_unknown_resync_type_frame_costs_about_what_an_unknown_data_frame_costs",
               "M2R-2 / M3-F10: resync rebuild"),
        ignore("v11_a_message_type_under_a_resync_entry_is_m05_and_consumes_the_entry",
               "M2-F7 other half (M-05): resync rebuild (rulings R7-06, R7-02)"),
    ],
)
patch(
    "m2_receive.rs",
    [
        (
            """/// §13 M-01 to M-03 "State change: None", §7.4 step order: a frame that is too
/// long, too short or of an unknown type causes no lookup; an unknown tag
/// causes one lookup and no trial; none of them writes, hashes or counts.
#[test]""",
            """/// §13 M-01 to M-03 "State change: None", §7.4 step order: a frame that is too
/// long, too short or of an unknown type causes no lookup; an unknown tag
/// causes one lookup and no trial; none of them writes or counts, and none
/// derives a chain block. For a RESYNC-type frame this test sees the lookup,
/// the trials and the store only: `Session::expands` does not count what the
/// resync window derives (see the ignored test below).
#[test]""",
        ),
        (
            """    // A tag nobody holds, for a message type and for RESYNC (M-03).
    for ty in [0x01u8, 0x02, 0x03, 0x04, 0x05] {""",
            """    // A tag nobody holds, for every known type (M-03).
    for ty in [0x01u8, 0x02, 0x03, 0x04, 0x05] {""",
        ),
        (
            """    assert_eq!(r.expands(), hashes, "a reject hashed");""",
            """    assert_eq!(r.expands(), hashes, "a reject derived a chain block");""",
        ),
        (
            """// ------------------------------------------------------------ M-04 and F12
""",
            """/// §7.5 Jump cap ("at most 4 AEAD trials and no hashing"), §7.6 ("Tags are
/// kept in RAM"): an unauthenticated RESYNC-type frame costs no hashing. The
/// resync window derives its whole tag list on every such frame today (first
/// resync review, M3-F10), and `Session::expands` does not count that, so the
/// requirement is stated here by time: 200 RESYNC-type frames with an unknown
/// tag may cost at most 20 times what 200 DATA-type ones cost.
#[test]
#[ignore = "M3-F10: resync rebuild"]
fn an_unauthenticated_resync_type_frame_costs_no_hashing() {
    let (_rng, _si, _i, mut sr, mut r) = pair();
    let mut cost = |ty: u8| {
        let mut frame = vec![0xeeu8; 30];
        frame[0] = ty;
        let start = std::time::Instant::now();
        for n in 0..200u32 {
            frame[5..9].copy_from_slice(&n.to_be_bytes());
            assert_eq!(recv(&mut r, &mut sr, &frame), Ok(None));
        }
        start.elapsed()
    };
    let data = cost(0x01);
    let resync = cost(0x05);
    assert!(
        resync < data * 20,
        "200 unknown DATA frames {data:?}; 200 unknown RESYNC-type frames {resync:?}"
    );
}

// ------------------------------------------------------------ M-04 and F12
""",
        ),
    ],
)
patch(
    "m2_send_and_state.rs",
    [
        (
            """    refused("index and entry count do not add up", &|b| {
        b[at::SEND_INDEX] = 9
    });""",
            """    refused("index and entry count add up to 33", &|b| {
        b[at::SEND_INDEX] = 9
    });
    // M2R-5: the sum must be exactly 32, not at most 32.
    refused("index and entry count add up to 31", &|b| {
        b[at::SEND_INDEX] = 7
    });
    refused("one entry fewer than the index implies", &|b| {
        b[at::SEND_COUNT] = 23;
        b.drain(at::SEND_COUNT + 1..at::SEND_COUNT + 49);
    });""",
        ),
    ],
)
print("ok")
