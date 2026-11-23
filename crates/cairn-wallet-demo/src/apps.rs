//! The two halves of the demo as plain library types, so the binaries and the
//! tests drive the same code: [`WalletApp`] builds the request and checks the
//! response, [`SignerApp`] shows the signer's own summary and answers.
//!
//! Frames, not files, cross between them; `carry` turns frames into UR lines.

use cairn_core::node::Output;
use cairn_core::{Fingerprint, MESHTASTIC};
use cairn_wallet_link::adapters::node::{ferry_for, max_body, receive, send_due, SendStop};
use cairn_wallet_link::address::Network;
use cairn_wallet_link::ferry::{Ferry, FerryConfig};
use cairn_wallet_link::protocol::{Decision, Message, RejectReason};
use cairn_wallet_link::psbt::{
    bip143_sighash_all, hash160, p2wpkh_script_code, parse_txout, Psbt, PSBT_IN_PARTIAL_SIG,
    PSBT_IN_WITNESS_UTXO,
};
use cairn_wallet_link::signer::{Signer, SignerOutput, Summary, UserEvent};
use k256::ecdsa::signature::hazmat::PrehashVerifier;
use k256::ecdsa::{Signature, VerifyingKey};

use crate::keys::{build_request_psbt, test_key, test_pubkey};
use crate::pairing::DemoNode;

/// The request id of the demo spend.
pub const REQUEST_ID: u32 = 1;

fn carriers(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

/// What the wallet learned from the response.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Signed; every input's signature verified against the BIP-143 digest.
    Approved {
        signed_psbt: Vec<u8>,
        inputs: usize,
    },
    Rejected(RejectReason),
}

pub struct WalletApp {
    node: DemoNode,
    ferry: Ferry,
    signer_fp: Fingerprint,
    request: Vec<u8>,
}

impl WalletApp {
    /// # Errors
    /// If no session with the signer is loaded.
    pub fn new(node: DemoNode, signer_fp: Fingerprint) -> Result<Self, String> {
        let ferry = ferry_for(&node, &signer_fp, FerryConfig::new(max_body(&MESHTASTIC)))
            .map_err(|e| format!("ferry: {e:?}"))?;
        Ok(WalletApp {
            node,
            ferry,
            signer_fp,
            request: build_request_psbt(),
        })
    }

    /// The unsigned PSBT the wallet asks to have signed.
    #[must_use]
    pub fn request_psbt(&self) -> &[u8] {
        &self.request
    }

    /// Queue the spend request and return the Cairn frames that carry it.
    ///
    /// # Errors
    /// If the request does not go out in one pass (the demo has no back
    /// channel to wait for acknowledgements).
    pub fn request_frames(&mut self, now_ms: u64) -> Result<Vec<Vec<u8>>, String> {
        let message = Message::SpendRequest {
            request_id: REQUEST_ID,
            psbt: self.request.clone(),
        };
        let bytes = message.encode().map_err(|e| format!("encode: {e:?}"))?;
        self.ferry
            .submit(&bytes)
            .map_err(|e| format!("submit: {e:?}"))?;
        let (outputs, stop) = send_due(&mut self.ferry, &mut self.node, &self.signer_fp, now_ms);
        if stop != SendStop::Done {
            return Err(format!("the request did not go out in one pass: {stop:?}"));
        }
        Ok(carriers(&outputs))
    }

    /// Take the signer's frames, and when they complete a SpendResponse
    /// return what it says. An approval is returned only after each input's
    /// signature verified against the digest of the request's own
    /// transaction.
    ///
    /// # Errors
    /// If no response is in the frames, or an approval does not verify.
    pub fn finish(&mut self, frames: &[Vec<u8>], now_ms: u64) -> Result<Outcome, String> {
        let mut found = None;
        for frame in frames {
            // `receive` passes the session binding to the ferry.
            let (_, got) = receive(
                &mut self.ferry,
                &mut self.node,
                &self.signer_fp,
                frame,
                now_ms,
            );
            for r in got {
                if let Ok(Some(payload)) = r {
                    found = Some(payload);
                }
            }
        }
        let payload = found.ok_or("no complete response in the signer's frames")?;
        match Message::decode(&payload).map_err(|e| format!("decode: {e:?}"))? {
            Message::SpendResponse {
                request_id,
                decision,
            } if request_id == REQUEST_ID => match decision {
                Decision::Approve(signed) => {
                    let inputs = verify_signed(&signed, &self.request, &test_pubkey())?;
                    Ok(Outcome::Approved {
                        signed_psbt: signed,
                        inputs,
                    })
                }
                Decision::Reject(reason) => Ok(Outcome::Rejected(reason)),
            },
            other => Err(format!("unexpected message: {other:?}")),
        }
    }
}

/// Check a signed PSBT: same transaction as the request, and a valid ECDSA
/// signature by `pubkey` over each input's BIP-143 digest. Returns the number
/// of inputs verified.
///
/// # Errors
/// What failed.
pub fn verify_signed(signed: &[u8], request: &[u8], pubkey: &[u8]) -> Result<usize, String> {
    let psbt = Psbt::parse(signed).map_err(|e| format!("signed PSBT: {e:?}"))?;
    let asked = Psbt::parse(request).map_err(|e| format!("request PSBT: {e:?}"))?;
    if psbt.tx.txid() != asked.tx.txid() {
        return Err("the signed transaction is not the one that was requested".into());
    }
    let vk = VerifyingKey::from_sec1_bytes(pubkey).map_err(|e| format!("pubkey: {e:?}"))?;
    let code = p2wpkh_script_code(&hash160(pubkey));
    let mut n = 0;
    for (i, map) in psbt.inputs.iter().enumerate() {
        let wu = psbt
            .input_value(i, PSBT_IN_WITNESS_UTXO)
            .ok_or("input without a witness UTXO")?;
        let value = parse_txout(wu)
            .map_err(|e| format!("witness UTXO: {e:?}"))?
            .value;
        let digest =
            bip143_sighash_all(&psbt.tx, i, &code, value).ok_or("no digest for the input")?;
        let sigs: Vec<_> = map
            .iter()
            .filter(|p| p.key_type == PSBT_IN_PARTIAL_SIG)
            .collect();
        let [sig] = sigs.as_slice() else {
            return Err(format!("input {i}: expected exactly one signature"));
        };
        let (_sighash_type, der) = sig.value.split_last().ok_or("empty signature")?;
        let signature =
            Signature::from_der(der).map_err(|e| format!("input {i}: bad DER: {e:?}"))?;
        vk.verify_prehash(&digest, &signature)
            .map_err(|e| format!("input {i}: signature does not verify: {e:?}"))?;
        n += 1;
    }
    if n == 0 {
        return Err("no inputs".into());
    }
    Ok(n)
}

/// What the signer's screen shows, as text. Amounts are satoshis.
#[must_use]
pub fn summary_text(s: &Summary) -> String {
    let mut t = format!(
        "SIGNER SCREEN (computed by the signer from the PSBT alone)\n  request {}   inputs {}   total in {} sat\n",
        s.request_id, s.inputs, s.total_in
    );
    for (n, o) in s.outputs.iter().enumerate() {
        t += &format!(
            "  output {n}: {} sat to {}{}\n",
            o.amount,
            o.address,
            if o.change { "   (change, ours)" } else { "" }
        );
    }
    t += &format!("  fee {} sat", s.fee);
    t
}

/// What the signer did with the request frames.
pub enum Request {
    /// A PSBT the signer accepts: show this and ask the user.
    Display(Summary),
    /// The signer already answered (it refused the PSBT or was busy).
    Answered,
    /// Nothing complete yet.
    None,
}

pub struct SignerApp {
    node: DemoNode,
    signer: Signer,
    wallet_fp: Fingerprint,
}

impl SignerApp {
    /// # Errors
    /// If no session with the wallet is loaded or the key is refused.
    pub fn new(node: DemoNode, wallet_fp: Fingerprint) -> Result<Self, String> {
        let ferry = ferry_for(&node, &wallet_fp, FerryConfig::new(max_body(&MESHTASTIC)))
            .map_err(|e| format!("ferry: {e:?}"))?;
        let signer = Signer::new(&test_key(), Network::Testnet, ferry)
            .map_err(|e| format!("signer key: {e:?}"))?;
        Ok(SignerApp {
            node,
            signer,
            wallet_fp,
        })
    }

    /// Take the wallet's frames.
    pub fn on_frames(&mut self, frames: &[Vec<u8>], now_ms: u64) -> Request {
        let mut result = Request::None;
        for frame in frames {
            let (_, got) = receive(
                &mut self.signer,
                &mut self.node,
                &self.wallet_fp,
                frame,
                now_ms,
            );
            for outs in got {
                for o in outs {
                    match o {
                        SignerOutput::Display(s) => result = Request::Display(s),
                        SignerOutput::Responded { .. } => result = Request::Answered,
                        SignerOutput::LinkBusy { .. } => {}
                    }
                }
            }
        }
        result
    }

    /// The user's answer, typed on the signer. Returns the signer's frames
    /// for the wallet (acknowledgements and the response).
    ///
    /// # Errors
    /// If the node refuses to send.
    pub fn answer(
        &mut self,
        summary: &Summary,
        approve: bool,
        now_ms: u64,
    ) -> Result<Vec<Vec<u8>>, String> {
        let (request_id, digest) = (summary.request_id, summary.digest);
        self.signer.on_user(UserEvent::Shown { request_id, digest });
        self.signer.on_user(if approve {
            UserEvent::Confirm { request_id, digest }
        } else {
            UserEvent::Reject { request_id }
        });
        self.frames_out(now_ms)
    }

    /// The signer's pending frames for the wallet.
    ///
    /// # Errors
    /// If the node refuses to send.
    pub fn frames_out(&mut self, now_ms: u64) -> Result<Vec<Vec<u8>>, String> {
        let (outputs, stop) = send_due(&mut self.signer, &mut self.node, &self.wallet_fp, now_ms);
        if stop != SendStop::Done {
            return Err(format!("the response did not go out in one pass: {stop:?}"));
        }
        Ok(carriers(&outputs))
    }

    /// Signatures made so far.
    #[must_use]
    pub fn signatures(&self) -> u64 {
        self.signer.signatures()
    }
}
