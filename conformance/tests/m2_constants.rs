#![forbid(unsafe_code)]
//! Milestone M2: constants of the message chain that had no test reading them
//! from the frozen specification (review finding M2-F16). Table values come
//! through `cairn_conformance::spec`; values the specification states in a
//! sentence are read from that sentence, which must occur exactly once.

use cairn_conformance::spec;
use cairn_core::chain::{ENTRIES_PER_BLOCK, MAX_BLOCK, MAX_JUMP};
use cairn_core::skipped::SKIPPED_CAP;
use cairn_core::{
    combine, open_frame, seal_frame, source_fits, Component, CoreError, Entry, FailureId,
    FrameType, Plain, Profile, RecvChain, ResyncFields, ResyncSend, SendChain, Skipped, FAST_LINK,
    MAX_CANDIDATES, MESHCORE, MESHTASTIC, RETICULUM,
};
use cairn_primitives::{aead, hkdf_expand_sha256, SecretBytes};

const SPEC_TEXT: &str = include_str!("../../docs/spec/cairn-wire-v0.3.md");

/// The unsigned integer that follows the only occurrence of `before`.
fn number_after(before: &str) -> u64 {
    let hits: Vec<&str> = SPEC_TEXT
        .match_indices(before)
        .map(|(at, _)| &SPEC_TEXT[at + before.len()..])
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "specification: {before:?} must occur exactly once"
    );
    leading_number(hits[0]).unwrap_or_else(|| panic!("specification: no number after {before:?}"))
}

/// The unsigned integer that precedes the only occurrence of `after`.
fn number_before(after: &str) -> u64 {
    let hits: Vec<&str> = SPEC_TEXT
        .match_indices(after)
        .map(|(at, _)| &SPEC_TEXT[..at])
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "specification: {after:?} must occur exactly once"
    );
    let digits: String = hits[0]
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("specification: no number before {after:?}"))
}

fn leading_number(text: &str) -> Option<u64> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn cell_number(cell: &str) -> usize {
    usize::try_from(leading_number(cell).unwrap_or_else(|| panic!("no leading number in {cell:?}")))
        .unwrap()
}

fn label(suffix: &str) -> String {
    let hits: Vec<String> = spec::labels()
        .into_iter()
        .filter(|l| l.ends_with(suffix))
        .collect();
    assert_eq!(hits.len(), 1, "one label ending in {suffix}");
    hits[0].clone()
}

fn expand<const N: usize>(key: &[u8; 32], info: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).unwrap();
    out
}

fn entries_per_block() -> u8 {
    u8::try_from(cell_number(&spec::suite_constant("Message keys per block"))).unwrap()
}

// ---------------------------------------------------------------- §7.1

#[test]
fn m2_frame_type_codes_equal_the_table() {
    let rows = spec::table_after("Frame types");
    let mut known = Vec::new();
    for row in &rows {
        let code =
            u8::from_str_radix(row.cells[0].trim_start_matches("0x"), 16).expect("a hex code");
        let ty = match row.cells[1].as_str() {
            "DATA" => FrameType::Data,
            "DATA_RK" => FrameType::DataRk,
            "CHUNK" => FrameType::Chunk,
            "ACK" => FrameType::Ack,
            "RESYNC" => FrameType::Resync,
            other => panic!("frame type {other:?} is not implemented"),
        };
        assert_eq!(ty.code(), code, "{}", row.cells[1]);
        assert_eq!(FrameType::from_code(code), Some(ty));
        // §7.4 step 5: the key source column decides M-05.
        let resync_source = row.cells[2] == "resync chain";
        assert!(resync_source || row.cells[2] == "message chain");
        assert_eq!(source_fits(resync_source, ty), Ok(()));
        assert_eq!(source_fits(!resync_source, ty), Err(FailureId::M05));
        known.push(code);
    }
    assert_eq!(known.len(), 5);
    for code in 0..=u8::MAX {
        assert_eq!(
            FrameType::from_code(code).is_some(),
            known.contains(&code),
            "code {code:#x}"
        );
    }
}

#[test]
fn m2_entry_layout_equals_the_table() {
    let fields = spec::frame_fields("message entry");
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["key", "nonce", "tag"]);
    let (key_len, nonce_len, tag_len) = (fields[0].1, fields[1].1, fields[2].1);
    assert_eq!(
        key_len + nonce_len + tag_len,
        spec::frame_total("message entry")
    );
    let aead_sizes = spec::suite_sizes("AES-256-GCM-SIV key, nonce, tag");
    assert_eq!((key_len, nonce_len), (aead_sizes[0], aead_sizes[1]));
    assert_eq!(vec![tag_len], spec::suite_sizes("Per-message tag"));

    let mut bytes = [0u8; 48];
    assert_eq!(bytes.len(), spec::frame_total("message entry"));
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::try_from(at).unwrap() + 1;
    }
    let entry = Entry::from_bytes(&bytes, false);
    assert_eq!(&entry.tag()[..], &bytes[key_len + nonce_len..]);
    let frame = seal_frame(
        entry,
        &Plain::Data {
            body: b"layout".to_vec(),
        },
    )
    .unwrap();
    // §7.1: type, tag, then the seal under the entry's key and nonce with AAD = type || tag.
    assert_eq!(&frame[1..1 + tag_len], &bytes[key_len + nonce_len..]);
    let key = SecretBytes::new(<[u8; 32]>::try_from(&bytes[..key_len]).unwrap());
    let nonce = <[u8; 12]>::try_from(&bytes[key_len..key_len + nonce_len]).unwrap();
    let plain = aead::open(&key, &nonce, &frame[..1 + tag_len], &frame[1 + tag_len..]).unwrap();
    assert_eq!(plain, b"layout");
}

// ---------------------------------------------------------------- §7.2

/// `BK_(j+1) = Expand(BK_j, chain/next)`, `entry(j,i) = Expand(BK_j, msg || u8(i), 48)`,
/// with the labels of the §3 registry (the reviewer's mutations 7 and 15).
#[test]
fn m2_block_derivation_uses_the_registry_labels() {
    let next_label = label("/chain/next");
    let msg_label = label("/v1/msg");
    let per_block = entries_per_block();
    assert_eq!(ENTRIES_PER_BLOCK, per_block);
    let chain_key = [0x42u8; 32];
    let mut chain = SendChain::new(0, SecretBytes::new(chain_key));
    assert!(chain.holds_block_key(&chain_key), "BK_0 = CK");
    let mut bk = chain_key;
    for block in 0..3u32 {
        let next_bk: [u8; 32] = expand(&bk, next_label.as_bytes());
        for index in 0..per_block {
            let mut info = msg_label.as_bytes().to_vec();
            info.push(index);
            let expected: [u8; 48] = expand(&bk, &info);
            assert_eq!(chain.next_position(), Ok((block, index, index == 0)));
            let (entry, entered) = chain.next_entry().unwrap();
            assert_eq!(entered, index == 0, "block {block} index {index}");
            assert_eq!(
                &entry.tag()[..],
                &expected[44..],
                "block {block} index {index}"
            );
            // The whole entry, not only its tag: it opens what the expected one seals.
            let sealed = seal_frame(
                Entry::from_bytes(&expected, false),
                &Plain::Ack { object_id: 1 },
            )
            .unwrap();
            assert!(open_frame(&[&entry], &sealed).is_ok());
            // Erasure on entry: BK_j is gone and BK_(j+1) is held.
            assert!(chain.holds_block_key(&next_bk) && !chain.holds_block_key(&bk));
            assert_eq!(chain.send_lease(), block + 1);
        }
        bk = next_bk;
    }
}

#[test]
fn m2_counter_maximum_equals_the_specification() {
    let block_bits = number_after("(block index `j < 2^");
    let counter_bits = number_after("Its maximum per chain is `2^");
    assert_eq!(u64::from(MAX_BLOCK), 1u64 << block_bits);
    assert_eq!(
        u64::from(MAX_BLOCK) * u64::from(entries_per_block()),
        1u64 << counter_bits
    );
    // The last block is usable to its last entry, and nothing after it (M-10).
    let last = MAX_BLOCK - 1;
    let mut chain = SendChain::restored(
        0,
        last,
        0,
        Vec::new(),
        SecretBytes::new([1; 32]),
        false,
        last,
    );
    for index in 0..entries_per_block() {
        assert!(
            chain.next_entry().is_ok(),
            "entry {index} of the last block"
        );
    }
    assert_eq!(
        chain.next_entry().map(|_| ()),
        Err(CoreError::Reject(FailureId::M10))
    );
    // A RESYNC cannot name a block at or beyond the limit either (§7.6, M-07).
    let mut skipped = Skipped::new();
    let mut recv = RecvChain::new(0, SecretBytes::new([1; 32])).unwrap();
    assert_eq!(
        recv.jump_to(MAX_BLOCK, &mut skipped),
        Err(CoreError::Reject(FailureId::M07))
    );
}

// ---------------------------------------------------------------- §7.4

#[test]
fn m2_candidate_limit_equals_the_specification() {
    let limit = usize::try_from(number_before(" candidates in table order")).unwrap();
    assert_eq!(MAX_CANDIDATES, limit);
    let tag_at = spec::frame_total("message entry") - spec::frame_fields("message entry")[2].1;
    let bytes = |n: usize| {
        let mut entry = [u8::try_from(n).unwrap() + 1; 48];
        entry[tag_at..].copy_from_slice(&[0x5a; 4]);
        entry
    };
    let held: Vec<Entry> = (0..=limit)
        .map(|n| Entry::from_bytes(&bytes(n), false))
        .collect();
    let refs: Vec<&Entry> = held.iter().collect();
    let frame_of = |n: usize| {
        seal_frame(
            Entry::from_bytes(&bytes(n), false),
            &Plain::Ack { object_id: 9 },
        )
        .unwrap()
    };
    // The last of the first `limit` candidates opens; the one after it is never tried.
    assert_eq!(
        open_frame(&refs, &frame_of(limit - 1)).map(|opened| opened.0),
        Ok(limit - 1)
    );
    assert_eq!(open_frame(&refs, &frame_of(limit)), Err(FailureId::M04));
}

/// §13 M-06: the lengths in the row are the ones `Plain::parse` enforces.
#[test]
fn m2_m06_lengths_equal_the_failure_table() {
    let rows = spec::table_after("§13");
    let row = rows
        .iter()
        .find(|row| row.cells[0] == "M-06")
        .expect("row M-06");
    let condition = row.cells[2].as_str();
    let in_row = |before: &str| {
        let hits: Vec<&str> = condition
            .match_indices(before)
            .map(|(at, _)| &condition[at + before.len()..])
            .collect();
        assert_eq!(hits.len(), 1, "M-06: {before:?}");
        usize::try_from(leading_number(hits[0]).expect("a number")).unwrap()
    };
    assert!(condition.contains("DATA body empty"));
    let rk = in_row("DATA_RK shorter than ");
    let ack = in_row("ACK not ");
    let resync = in_row("RESYNC not ");
    let chunk = in_row("CHUNK shorter than ");
    assert_eq!(rk, spec::frame_total("DATA_RK plaintext"));
    assert_eq!(ack, spec::frame_total("ACK plaintext"));
    assert_eq!(resync, spec::frame_total("RESYNC plaintext"));
    // CHUNK: the 6-byte header and the smallest payload of §2.
    let header = spec::suite_sizes("Chunk header")[0];
    let smallest = cell_number(&spec::suite_constant("Chunk payload length"));
    assert_eq!(chunk, header + smallest);

    let m06 = |ty, len: usize| Plain::parse(ty, &vec![0u8; len]) == Err(FailureId::M06);
    assert!(m06(FrameType::Data, 0) && !m06(FrameType::Data, 1));
    assert!(m06(FrameType::DataRk, rk - 1) && !m06(FrameType::DataRk, rk));
    assert!(
        m06(FrameType::Ack, ack - 1) && !m06(FrameType::Ack, ack) && m06(FrameType::Ack, ack + 1)
    );
    assert!(m06(FrameType::Chunk, chunk - 1) && !m06(FrameType::Chunk, chunk));
    assert!(
        m06(FrameType::Resync, resync - 1)
            && !m06(FrameType::Resync, resync)
            && m06(FrameType::Resync, resync + 1)
    );
    // "absorb not 0 or 1", "flags not 0x00 or 0x01": the last byte of each fixed part.
    for (ty, len) in [(FrameType::DataRk, rk), (FrameType::Resync, resync)] {
        for (value, valid) in [(0u8, true), (1, true), (2, false), (0xff, false)] {
            let mut bytes = vec![0u8; len];
            bytes[len - 1] = value;
            assert_eq!(
                Plain::parse(ty, &bytes).is_ok(),
                valid,
                "{ty:?} last byte {value}"
            );
        }
    }
    // The RESYNC fields are u32 big-endian in the table's order.
    let fields = spec::frame_fields("RESYNC plaintext");
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["epoch", "block", "ack_epoch", "ack_block", "flags"]);
    let wire: Vec<u8> = (1..=17u8).collect();
    let mut expected = wire.clone();
    expected[16] = 1;
    let parsed = Plain::parse(FrameType::Resync, &expected).unwrap();
    assert_eq!(
        parsed,
        Plain::Resync(ResyncFields {
            epoch: 0x0102_0304,
            block: 0x0506_0708,
            ack_epoch: 0x090a_0b0c,
            ack_block: 0x0d0e_0f10,
            capped: true,
        })
    );
    assert_eq!(parsed.encode(), expected);
}

// ---------------------------------------------------------------- §7.5, §7.6

#[test]
fn m2_window_and_cap_constants_equal_the_specification() {
    let window = cell_number(&spec::suite_constant("Skipped-key window"));
    assert_eq!(SKIPPED_CAP, window);
    let mut skipped = Skipped::new();
    for n in 0..=u32::try_from(window).unwrap() {
        skipped.push(0, n, Entry::from_bytes(&[1u8; 48], false));
    }
    assert_eq!(skipped.len(), window);
    assert!(
        !skipped.contains(0, 0) && skipped.contains(0, 1),
        "the lowest counter went"
    );

    // §7.6 Send cap: "MUST NOT enter a block j >= A + 240" for a user frame.
    let cap = u32::try_from(number_after("MUST NOT enter a block j >= A + ")).unwrap();
    let send = ResyncSend::new();
    assert!(send.may_enter(cap - 1, false) && !send.may_enter(cap, false));

    // §7.6 Receiver window: resync tags "for j from w to b + 256".
    let reach = u32::try_from(number_after("for j from w to b + ")).unwrap();
    assert_eq!(MAX_JUMP, reach);
    let mut chain = RecvChain::new(0, SecretBytes::new([3u8; 32])).unwrap();
    let mut parked = Skipped::new();
    assert_eq!(
        chain.jump_to(reach + 1, &mut parked),
        Err(CoreError::Reject(FailureId::M07))
    );
    assert_eq!(chain.jump_to(reach, &mut parked), Ok(()));
    assert_eq!(chain.current_block(), reach);
}

// ---------------------------------------------------------------- §12, §10.5

/// `a + b / c + d` at the start of a §12 allowance cell.
fn allowances(cell: &str) -> ((u16, u16), (u16, u16)) {
    let pair = |text: &str| {
        let (a, b) = text
            .split_once(" + ")
            .unwrap_or_else(|| panic!("no pair in {text:?}"));
        (
            u16::try_from(cell_number(a.trim())).unwrap(),
            u16::try_from(cell_number(b.trim())).unwrap(),
        )
    };
    let (low, high) = cell
        .split_once(" / ")
        .unwrap_or_else(|| panic!("no two pairs in {cell:?}"));
    (pair(low), pair(high))
}

#[test]
fn m2_every_profile_equals_the_tables() {
    let carriers = spec::table_after("§12");
    let budgets = spec::table_after("§10.5");
    let overhead = spec::frame_total("message");
    let header = spec::suite_sizes("Chunk header")[0];
    let cases: [(&Profile, &str, &str); 4] = [
        (&MESHTASTIC, "Meshtastic", "Meshtastic"),
        (&MESHCORE, "MeshCore", "MeshCore"),
        (&RETICULUM, "Reticulum", "Reticulum, fast link, QR or text"),
        (&FAST_LINK, "Fast link", "Reticulum, fast link, QR or text"),
    ];
    for (profile, carrier, budget_row) in cases {
        let row = carriers
            .iter()
            .find(|row| row.cells[0].starts_with(carrier))
            .unwrap_or_else(|| panic!("no §12 row for {carrier}"));
        assert_eq!(
            profile.max_frame,
            cell_number(&row.cells[1]),
            "{carrier}: largest frame"
        );
        assert_eq!(
            profile.chunk_payload,
            cell_number(&row.cells[3]),
            "{carrier}: chunk payload"
        );
        let (at_20, at_40) = allowances(&row.cells[4]);
        assert_eq!(
            (profile.allowance_20, profile.allowance_40),
            (at_20, at_40),
            "{carrier}: §12 allowances"
        );
        // The same allowances in the §10.5 table: "n_A + n_B = total, product".
        let budget = budgets
            .iter()
            .find(|row| row.cells[0] == budget_row)
            .unwrap_or_else(|| panic!("no §10.5 row {budget_row:?}"));
        assert_eq!(
            profile.chunk_payload,
            cell_number(&budget.cells[1]),
            "{carrier}: §10.5 P"
        );
        for (cell, (a, b)) in [(&budget.cells[5], at_20), (&budget.cells[7], at_40)] {
            assert!(
                cell.starts_with(&format!("{a} + {b} = {},", a + b)),
                "{carrier}: §10.5 cell {cell:?}"
            );
        }
    }
    // Where a carrier's frame limit sets the chunk payload: frame - 21 - 6.
    for profile in [&MESHTASTIC, &MESHCORE] {
        assert_eq!(
            profile.chunk_payload,
            profile.max_frame - overhead - header,
            "{}",
            profile.name
        );
    }
    // Pacing and burst: Meshtastic states them, MeshCore says "as Meshtastic",
    // Reticulum and the fast link set none.
    let cell = |carrier: &str| {
        carriers
            .iter()
            .find(|row| row.cells[0].starts_with(carrier))
            .unwrap()
            .cells[5]
            .clone()
    };
    let pacing = cell("Meshtastic");
    let after = |before: &str| {
        let (_, rest) = pacing
            .split_once(before)
            .unwrap_or_else(|| panic!("no {before:?} in the pacing cell"));
        leading_number(rest).expect("a number")
    };
    assert_eq!(u64::from(MESHTASTIC.chunk_gap_ms), after("at least "));
    assert!(pacing.contains(&format!(
        "at least {} ms between chunk frames",
        MESHTASTIC.chunk_gap_ms
    )));
    assert_eq!(u64::from(MESHTASTIC.chunk_burst), after("at most "));
    assert_eq!(cell("MeshCore"), "as Meshtastic");
    assert_eq!(
        (MESHCORE.chunk_gap_ms, MESHCORE.chunk_burst),
        (MESHTASTIC.chunk_gap_ms, MESHTASTIC.chunk_burst)
    );
    assert!(cell("Reticulum").contains("not set by Cairn"));
    assert_eq!(cell("Fast link"), "None");
    for profile in [&RETICULUM, &FAST_LINK] {
        assert_eq!(
            (profile.chunk_gap_ms, profile.chunk_burst),
            (0, 0),
            "{}",
            profile.name
        );
    }
    // The largest chunk payload is the §2 maximum.
    let range = spec::suite_constant("Chunk payload length");
    let (_, most) = range.split_once(" to ").expect("a range");
    assert_eq!(RETICULUM.chunk_payload, cell_number(most));
    assert_eq!(FAST_LINK.chunk_payload, cell_number(most));
}

// ---------------------------------------------------------------- §4.2

/// "Reject: `n = 0`; any `ss` of length 0; any length field exceeding 2^32 - 1",
/// and n is "1 to 255".
#[test]
fn m2_combine_rejects_every_listed_case() {
    let label = label("/ratchet/step");
    let fp = [0u8; 32];
    let component = |ss: &'static [u8]| Component {
        name: "root",
        ss,
        ct: b"",
        pk: b"",
    };
    let run = |ctx: &[u8], components: &[Component<'_>]| {
        combine(&label, 1, &fp, &fp, &fp, ctx, components).map(|_| ())
    };
    assert!(run(b"", &[component(&[1u8; 32])]).is_ok());
    assert!(matches!(run(b"", &[]), Err(CoreError::Prim(_))), "n = 0");
    assert!(
        matches!(run(b"", &[component(b"")]), Err(CoreError::Prim(_))),
        "empty ss"
    );
    assert!(
        matches!(
            run(b"", &[component(&[1u8; 32]), component(b"")]),
            Err(CoreError::Prim(_))
        ),
        "empty ss in a later component"
    );
    let most: Vec<Component<'_>> = (0..255).map(|_| component(&[1u8; 32])).collect();
    assert!(run(b"", &most).is_ok(), "n = 255");
    let too_many: Vec<Component<'_>> = (0..256).map(|_| component(&[1u8; 32])).collect();
    assert!(
        matches!(run(b"", &too_many), Err(CoreError::Prim(_))),
        "n = 256"
    );
}

/// A field of 2^32 bytes does not fit the u32 length prefix. The buffer is
/// zero pages that are never touched, so the test costs address space only.
#[cfg(target_pointer_width = "64")]
#[test]
fn m2_combine_rejects_a_field_longer_than_u32() {
    let label = label("/ratchet/step");
    let fp = [0u8; 32];
    let huge = vec![0u8; 1usize << 32];
    let components = [Component {
        name: "root",
        ss: &[1u8; 32],
        ct: b"",
        pk: b"",
    }];
    let out = combine(&label, 1, &fp, &fp, &fp, &huge, &components);
    assert!(matches!(out, Err(CoreError::Prim(_))));
}
