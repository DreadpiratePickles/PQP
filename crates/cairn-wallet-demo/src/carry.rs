//! Cairn frames as UR lines (one part per line) and back, and terminal QR
//! codes of those lines.

use cairn_wallet_link::adapters::ur::{to_qr_text, Progress, UrDecoder, UrEncoder, TYPE_FRAME};
use qrcode::render::unicode::Dense1x2;
use qrcode::{EcLevel, QrCode};

/// Most message bytes in one UR part. A Cairn frame (at most 233 bytes on the
/// Meshtastic profile) is a few parts; each part is a small QR code.
pub const MAX_FRAGMENT: usize = 100;

/// Every frame as its fixed-rate UR parts, in order.
///
/// # Errors
/// A description of the UR error.
pub fn frames_to_ur(frames: &[Vec<u8>]) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for f in frames {
        let mut enc = UrEncoder::new(TYPE_FRAME, f, MAX_FRAGMENT).map_err(|e| format!("{e:?}"))?;
        lines.extend(enc.fixed_parts().map_err(|e| format!("{e:?}"))?);
    }
    Ok(lines)
}

/// The frames in `text`: UR lines (blank lines and `#` comments skipped),
/// each frame's parts together and in any order within the frame.
///
/// # Errors
/// A line that is not a valid part, or a frame left incomplete at the end.
pub fn ur_to_frames(text: &str) -> Result<Vec<Vec<u8>>, String> {
    let mut dec = UrDecoder::new(TYPE_FRAME).map_err(|e| format!("{e:?}"))?;
    let mut frames = Vec::new();
    let mut pending = false;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match dec.receive(line) {
            Ok(Progress::Done(f)) => {
                frames.push(f);
                pending = false;
            }
            Ok(Progress::Pending { .. }) => pending = true,
            Err(e) => return Err(format!("line {}: {e:?}", n + 1)),
        }
    }
    if pending {
        return Err("the last frame is incomplete (missing parts)".into());
    }
    Ok(frames)
}

/// A terminal QR code of one UR part (uppercase, so QR alphanumeric mode).
///
/// # Errors
/// If the text does not fit a QR code.
pub fn qr_art(part: &str) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(to_qr_text(part).as_bytes(), EcLevel::L)
        .map_err(|e| format!("QR: {e:?}"))?;
    Ok(code.render::<Dense1x2>().quiet_zone(true).build())
}
