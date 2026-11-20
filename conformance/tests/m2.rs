#![forbid(unsafe_code)]
//! Milestone M2: labels, frames and the message chain, read from the frozen specification.

use std::collections::BTreeSet;

use cairn_conformance::spec;
use cairn_core::{
    combine, open_frame, source_fits, Component, FailureId, FrameType, Plain, SendChain, Skipped,
    FAST_LINK, MESHCORE, MESHTASTIC, RETICULUM,
};
use cairn_primitives::{hkdf_expand_sha256, SecretBytes};

fn label_set() -> BTreeSet<String> {
    spec::labels().into_iter().collect()
}

#[test]
fn m2_labels_equal_registry() {
    let code: BTreeSet<String> = cairn_core::all_labels()
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(code, label_set());
}

#[test]
fn m2_failure_ids_equal_table() {
    let code: Vec<&str> = FailureId::all().iter().map(|id| id.as_str()).collect();
    let spec_ids = spec::failure_ids();
    assert_eq!(
        code,
        spec_ids.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

fn cell_number(cell: &str) -> usize {
    let digits: String = cell.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().expect(cell)
}

#[test]
fn m2_profiles_equal_tables() {
    let rows = spec::table_after("§12");
    let by_name = |needle: &str| {
        rows.iter()
            .find(|row| row.cells[0].starts_with(needle))
            .unwrap_or_else(|| panic!("no {needle}"))
    };
    let mesh = by_name("Meshtastic");
    assert_eq!(MESHTASTIC.max_frame, cell_number(&mesh.cells[1]));
    assert_eq!(MESHTASTIC.chunk_payload, cell_number(&mesh.cells[3]));
    assert_eq!(MESHTASTIC.allowance_20, (12, 11));
    assert_eq!(MESHTASTIC.allowance_40, (17, 17));
    let core = by_name("MeshCore");
    assert_eq!(MESHCORE.max_frame, cell_number(&core.cells[1]));
    assert_eq!(MESHCORE.chunk_payload, cell_number(&core.cells[3]));
    let fast = by_name("Fast link");
    assert_eq!(FAST_LINK.max_frame, cell_number(&fast.cells[1]));
    assert_eq!(RETICULUM.chunk_payload, FAST_LINK.chunk_payload);
    assert!(!RETICULUM.has_phy);
    assert!(MESHTASTIC.has_phy);
    let allowance = spec::table_after("§10.5");
    let mesh_budget = allowance
        .iter()
        .find(|row| row.cells[0] == "Meshtastic")
        .unwrap();
    assert!(mesh_budget
        .cells
        .iter()
        .any(|cell| cell.contains("12 + 11")));
    assert!(mesh_budget
        .cells
        .iter()
        .any(|cell| cell.contains("17 + 17")));
}

#[test]
fn m2_frame_overhead() {
    let overhead = spec::frame_total("message");
    let entry = EntryBytes::message();
    for plain in [
        Plain::Data {
            body: b"ab".to_vec(),
        },
        Plain::DataRk {
            ratchet_pk: [1; 32],
            absorb: false,
            body: b"z".to_vec(),
        },
        Plain::Chunk { chunk: vec![0; 38] },
        Plain::Ack { object_id: 7 },
        Plain::Resync(cairn_core::ResyncFields {
            epoch: 1,
            block: 2,
            ack_epoch: 0,
            ack_block: 1,
            capped: false,
        }),
    ] {
        let body_len = plain.encode().len();
        let frame = cairn_core::seal_frame(entry.fresh(), &plain).unwrap();
        assert_eq!(frame.len() - body_len, overhead);
    }
}

struct EntryBytes;

impl EntryBytes {
    fn message() -> Self {
        Self
    }

    fn fresh(&self) -> cairn_core::Entry {
        cairn_core::Entry::from_bytes(&[9u8; 48], false)
    }
}

#[test]
fn m2_combine_layout() {
    let label = label_set()
        .into_iter()
        .find(|l| l.ends_with("/ratchet/step"))
        .unwrap();
    let fp_i = [1u8; 32];
    let fp_r = [2u8; 32];
    let th = [3u8; 32];
    let ctx = [4u8, 5, 6, 7];
    let components = [
        Component {
            name: "root",
            ss: &[9u8; 32],
            ct: b"",
            pk: b"",
        },
        Component {
            name: "x25519",
            ss: &[8u8; 32],
            ct: &[7u8; 32],
            pk: &[6u8; 32],
        },
        Component {
            name: "braid",
            ss: &[5u8; 32],
            ct: b"",
            pk: b"",
        },
    ];
    let mut ikm = Vec::new();
    let push = |out: &mut Vec<u8>, bytes: &[u8]| {
        out.extend_from_slice(&u32::try_from(bytes.len()).unwrap().to_be_bytes());
        out.extend_from_slice(bytes);
    };
    push(&mut ikm, label.as_bytes());
    ikm.push(0x01);
    push(&mut ikm, &fp_i);
    push(&mut ikm, &fp_r);
    push(&mut ikm, &th);
    push(&mut ikm, &ctx);
    ikm.push(3);
    for component in &components {
        push(&mut ikm, component.name.as_bytes());
        push(&mut ikm, component.ss);
        push(&mut ikm, component.ct);
        push(&mut ikm, component.pk);
    }
    let produced = combine(&label, 0x01, &fp_i, &fp_r, &th, &ctx, &components).unwrap();
    let prk = cairn_primitives::hkdf_extract_sha256(&[0u8; 32], &ikm);
    let mut expect = [0u8; 32];
    hkdf_expand_sha256(&prk, label.as_bytes(), &mut expect).unwrap();
    assert_eq!(produced.expose(), &expect);
}

#[test]
fn m2_combine_rejects() {
    let label = "cairn/v1/ratchet/step";
    let fp = [0u8; 32];
    let err = combine(label, 1, &fp, &fp, &fp, b"", &[]).unwrap_err();
    assert!(matches!(err, cairn_core::CoreError::Prim(_)));
    let empty = [Component {
        name: "root",
        ss: b"",
        ct: b"",
        pk: b"",
    }];
    assert!(combine(label, 1, &fp, &fp, &fp, b"", &empty).is_err());
}

#[test]
fn m2_plaintext_codecs() {
    assert_eq!(spec::frame_total("DATA plaintext"), 0);
    assert_eq!(spec::frame_total("DATA_RK plaintext"), 33);
    assert_eq!(spec::frame_total("ACK plaintext"), 2);
    assert_eq!(spec::frame_total("RESYNC plaintext"), 17);
    let data = Plain::Data {
        body: b"hi".to_vec(),
    };
    assert_eq!(Plain::parse(FrameType::Data, &data.encode()).unwrap(), data);
    let rk = Plain::DataRk {
        ratchet_pk: [2; 32],
        absorb: true,
        body: vec![],
    };
    assert_eq!(Plain::parse(FrameType::DataRk, &rk.encode()).unwrap(), rk);
    assert_eq!(source_fits(false, FrameType::Data), Ok(()));
}

#[test]
fn m2_fast_link_record() {
    assert_eq!(spec::frame_total("fast link record"), 2);
    let frame = vec![1u8, 2, 3];
    let record = cairn_core::fast_link_record(&frame).unwrap();
    assert_eq!(&record[..2], &3u16.to_be_bytes());
    let (frames, used) = cairn_core::split_fast_link(&record).unwrap();
    assert_eq!(used, record.len());
    assert_eq!(frames[0], frame.as_slice());
}

#[test]
fn m2_block_derivation_and_erasure() {
    assert_eq!(spec::frame_total("message entry"), 48);
    let secret = [4u8; 32];
    let mut chain = SendChain::new(0, SecretBytes::new(secret));
    let (entry, entered) = chain.next_entry().unwrap();
    assert!(entered);
    assert!(!chain.holds_block_key(&secret));
    assert_eq!(chain.send_lease(), 1);
    let _ = entry;
}

#[test]
fn m2_counter_maximum_and_skipped_cap() {
    let window = spec::suite_constant("Skipped-key window");
    assert!(window.starts_with("64"));
    let mut skipped = Skipped::new();
    for n in 0..64u32 {
        skipped.push(0, n, cairn_core::Entry::from_bytes(&[1u8; 48], false));
    }
    skipped.push(0, 100, cairn_core::Entry::from_bytes(&[2u8; 48], false));
    assert_eq!(skipped.len(), 64);
    assert!(cairn_core::chain::MAX_BLOCK == 1 << 19);
}

#[test]
fn m2_s13_m_01() {
    assert_eq!(open_frame(&[], &[0u8; 20]), Err(FailureId::M01));
}

#[test]
fn m2_s13_m_02() {
    let entry = cairn_core::Entry::from_bytes(&[3u8; 48], false);
    let mut frame = vec![0x09];
    frame.extend_from_slice(&entry.tag());
    frame.extend_from_slice(&[0u8; 16]);
    assert_eq!(open_frame(&[&entry], &frame), Err(FailureId::M02));
}
