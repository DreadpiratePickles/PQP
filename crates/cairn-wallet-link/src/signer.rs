//! The signing device's state machine (plan Phase B2), for test keys only.
//!
//! ```text
//! Idle -> Receiving -> Displaying -> AwaitingConfirm -> Signing -> Sending -> Idle
//!                          |               |
//!                          +---- Reject ---+--> Sending -> Idle
//! ```
//!
//! - **Receiving:** the signer's ferry holds part of a message.
//! - **Displaying:** a SpendRequest arrived; the signer parsed and checked the
//!   PSBT itself and emits a [`Summary`] (each output's address and amount,
//!   the fee) computed from the PSBT alone. The platform draws it and reports
//!   [`UserEvent::Shown`].
//! - **AwaitingConfirm:** waits for the physical [`UserEvent::Confirm`] that
//!   names this request's id *and* the digest of the PSBT that was displayed.
//!   Any other event changes nothing.
//! - **Signing:** signs every input (BIP-143, SIGHASH_ALL), verifies each
//!   signature, adds them as PSBT_IN_PARTIAL_SIG.
//! - **Sending:** the SpendResponse is queued on the ferry; the next
//!   [`Signer::poll`] hands its pieces to the carrier and returns to Idle (the
//!   ferry then retransmits on its own).
//!
//! v1 scope (decisions of 2026-11-23, fail closed): every input is P2WPKH to
//! this signer's key with both PSBT_IN_WITNESS_UTXO and
//! PSBT_IN_NON_WITNESS_UTXO present and consistent (the BIP-174 defence
//! against the BIP-143 fee attack); SIGHASH_ALL only; every output a segwit
//! version 0 script with a non-zero amount; no pair outside a short allow
//! list. Anything else is answered `Reject(Unsupported)` without a display.
//!
//! The key never leaves this type: no accessor returns it, no output carries
//! it, and [`Signer`]'s `Debug` prints only the state.

use alloc::string::String;
use alloc::vec::Vec;
use k256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use k256::ecdsa::{Signature, SigningKey, VerifyingKey};

use crate::address::{segwit_v0_address, Network};
use crate::ferry::{Ferry, FerryEvent, Outgoing, Tag, MAX_OUTGOING};
use crate::protocol::{Decision, Message, RejectReason};
use crate::psbt::{
    bip143_sighash_all, hash160, p2wpkh_script_code, parse_txout, sha256, Pair, Psbt, Tx,
    MAX_MONEY, PSBT_GLOBAL_UNSIGNED_TX, PSBT_GLOBAL_VERSION, PSBT_GLOBAL_XPUB,
    PSBT_IN_BIP32_DERIVATION, PSBT_IN_NON_WITNESS_UTXO, PSBT_IN_PARTIAL_SIG, PSBT_IN_SIGHASH_TYPE,
    PSBT_IN_WITNESS_UTXO, PSBT_OUT_BIP32_DERIVATION, SIGHASH_ALL,
};

/// Inputs and outputs of one transaction at most (this build's bound).
pub const MAX_INPUTS: usize = 64;
pub const MAX_OUTPUTS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Idle,
    Receiving,
    Displaying,
    AwaitingConfirm,
    Signing,
    Sending,
}

/// What the user did on the signer's own buttons or screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UserEvent {
    /// The screen finished drawing the summary of `request_id`.
    Shown {
        request_id: u32,
        digest: [u8; 32],
    },
    /// Approve `request_id`, whose displayed summary had `digest`.
    Confirm {
        request_id: u32,
        digest: [u8; 32],
    },
    Reject {
        request_id: u32,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OutputLine {
    pub address: String,
    pub amount: u64,
    /// Pays this signer's own key.
    pub change: bool,
}

/// What the screen shows, computed by the signer from the PSBT alone.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Summary {
    pub request_id: u32,
    /// SHA-256 of the PSBT bytes as received.
    pub digest: [u8; 32],
    pub inputs: usize,
    pub total_in: u64,
    pub outputs: Vec<OutputLine>,
    pub fee: u64,
}

/// What the signer asks the platform to do or tells it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SignerOutput {
    /// Draw this summary, then report [`UserEvent::Shown`].
    Display(Summary),
    /// A SpendResponse for `request_id` was queued.
    Responded { request_id: u32, approved: bool },
    /// The link's outgoing queue is full, so nothing for `request_id` was
    /// signed, sent or changed; the user may confirm or reject again later.
    LinkBusy { request_id: u32 },
}

/// Why a PSBT was refused before display.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PolicyError {
    Parse(crate::psbt::PsbtError),
    /// A pair outside v1's allow list.
    UnsupportedField,
    NoInputs,
    NoOutputs,
    TooMany,
    MissingUtxo,
    /// PSBT_IN_NON_WITNESS_UTXO does not hash to the prevout, lacks the
    /// output, or disagrees with PSBT_IN_WITNESS_UTXO.
    UtxoMismatch,
    /// An input that is not P2WPKH to this signer's key.
    NotOurs,
    /// Two inputs spend the same outpoint (the fee shown would count it
    /// twice).
    DuplicateInput,
    UnsupportedSighash,
    /// An output script v1 cannot render (anything but segwit version 0).
    UnsupportedOutput,
    ZeroAmount,
    /// A sum above `MAX_MONEY`, or the outputs exceed the inputs.
    BadAmounts,
}

struct Pending {
    request_id: u32,
    digest: [u8; 32],
    psbt: Psbt,
    amounts: Vec<u64>,
}

pub struct Signer {
    key: SigningKey,
    pubkey: [u8; 33],
    pkh: [u8; 20],
    network: Network,
    ferry: Ferry,
    state: State,
    pending: Option<Pending>,
    signatures: u64,
}

impl core::fmt::Debug for Signer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Signer")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// The signer could not be built: the secret is not a valid secp256k1 key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BadKey;

impl Signer {
    /// A signer holding the test key `secret` that talks through `ferry`.
    /// The caller should zeroize its copy of `secret`; the signer's copy is
    /// zeroized when it drops (`k256`'s `SigningKey`).
    ///
    /// # Errors
    /// [`BadKey`] for zero or a value not below the group order.
    pub fn new(secret: &[u8; 32], network: Network, ferry: Ferry) -> Result<Self, BadKey> {
        let key = SigningKey::from_slice(secret).map_err(|_| BadKey)?;
        let point = key.verifying_key().to_sec1_point(true);
        let mut pubkey = [0u8; 33];
        let bytes = point.as_bytes();
        if bytes.len() != 33 {
            return Err(BadKey);
        }
        pubkey.copy_from_slice(bytes);
        Ok(Self {
            key,
            pkh: hash160(&pubkey),
            pubkey,
            network,
            ferry,
            state: State::Idle,
            pending: None,
            signatures: 0,
        })
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// The compressed public key the signer signs with.
    #[must_use]
    pub fn pubkey(&self) -> [u8; 33] {
        self.pubkey
    }

    /// Signatures made since this signer was built.
    #[must_use]
    pub fn signatures(&self) -> u64 {
        self.signatures
    }

    /// The summary of the request being displayed or awaiting confirmation.
    #[must_use]
    pub fn summary(&self) -> Option<Summary> {
        let p = self.pending.as_ref()?;
        self.summarise(p).ok()
    }

    /// Run the v1 checks on `psbt` and compute its summary, changing
    /// nothing: the same path a SpendRequest takes before display.
    ///
    /// # Errors
    /// The [`PolicyError`] that refuses it.
    pub fn inspect(&self, request_id: u32, psbt: &[u8]) -> Result<Summary, PolicyError> {
        let pending = self.check(request_id, psbt)?;
        self.summarise(&pending)
    }

    #[must_use]
    pub fn ferry(&self) -> &Ferry {
        &self.ferry
    }

    /// Bodies for the carrier; see [`Ferry::poll`]. Leaves Sending.
    pub fn poll(&mut self, now_ms: u64) -> Vec<Outgoing> {
        let out = self.ferry.poll(now_ms);
        self.ferry_events();
        if self.state == State::Sending {
            self.state = State::Idle;
        }
        out
    }

    /// See [`Ferry::unsent`].
    pub fn unsent(&mut self, tag: Tag) {
        self.ferry.unsent(tag);
    }

    /// The session under the ferry was replaced (a re-pair): talk through
    /// `fresh` from now on. The request in hand, if any, is dropped and the
    /// signer is Idle, so a Confirm of what was on screen signs nothing; a
    /// response not yet acked is not sent on the new session. The platform
    /// clears its screen when [`Signer::state`] is Idle.
    pub(crate) fn renew_ferry(&mut self, fresh: Ferry) {
        self.ferry.renew(fresh);
        self.ferry_events();
        self.pending = None;
        self.state = State::Idle;
    }

    fn ferry_events(&mut self) {
        // The signer does not retry a response: a lost one makes the wallet
        // time out and ask again, and the user confirms again.
        let events: Vec<FerryEvent> = self.ferry.take_events();
        drop(events);
    }

    /// One body from the carrier, received under `session` (see
    /// [`Ferry::on_body`]). A body from another session than the ferry's
    /// changes nothing and returns nothing.
    pub fn on_body(
        &mut self,
        body: &[u8],
        session: Option<[u8; 32]>,
        now_ms: u64,
    ) -> Vec<SignerOutput> {
        let mut out = Vec::new();
        let received = self.ferry.on_body(body, session, now_ms);
        self.ferry_events();
        if let Ok(Some(payload)) = received {
            if let Ok(message) = Message::decode(&payload) {
                self.on_message(message, &mut out);
            }
        }
        match self.state {
            State::Idle if self.ferry.receiving() > 0 => self.state = State::Receiving,
            State::Receiving if self.ferry.receiving() == 0 => self.state = State::Idle,
            _ => {}
        }
        out
    }

    /// `true` when the ferry can take the response to the request in hand.
    fn slot_free(&self) -> bool {
        self.ferry.queued() < MAX_OUTGOING
    }

    /// Queue a reply that is not the response to the request in hand (Pong,
    /// IdentityResponse, Busy). It never takes the last outgoing slot, which
    /// stays reserved for that response.
    fn side_reply(&mut self, message: &Message) {
        if self.ferry.queued() + 1 >= MAX_OUTGOING {
            return;
        }
        if let Ok(bytes) = message.encode() {
            let _ = self.ferry.submit(&bytes);
        }
    }

    /// Queue the SpendResponse for `request_id`; `false` when it was not
    /// queued (no slot, or too large to encode).
    fn respond(
        &mut self,
        request_id: u32,
        decision: Decision,
        out: &mut Vec<SignerOutput>,
    ) -> bool {
        let approved = matches!(decision, Decision::Approve(_));
        let message = Message::SpendResponse {
            request_id,
            decision,
        };
        let queued = match message.encode() {
            Ok(bytes) => self.ferry.submit(&bytes).is_ok(),
            Err(_) => false,
        };
        if queued {
            out.push(SignerOutput::Responded {
                request_id,
                approved,
            });
        }
        queued
    }

    fn on_message(&mut self, message: Message, out: &mut Vec<SignerOutput>) {
        match message {
            Message::SpendRequest { request_id, psbt } => {
                if !matches!(self.state, State::Idle | State::Receiving) {
                    self.side_reply(&Message::SpendResponse {
                        request_id,
                        decision: Decision::Reject(RejectReason::Busy),
                    });
                    return;
                }
                match self.check(request_id, &psbt) {
                    Ok(pending) => match self.summarise(&pending) {
                        Ok(summary) => {
                            self.pending = Some(pending);
                            self.state = State::Displaying;
                            out.push(SignerOutput::Display(summary));
                        }
                        Err(_) => self.refuse(request_id, out),
                    },
                    Err(_) => self.refuse(request_id, out),
                }
            }
            Message::Ping { token } => {
                self.side_reply(&Message::Pong { token });
            }
            Message::IdentityChallenge { challenge } => {
                self.side_reply(&Message::IdentityResponse {
                    challenge,
                    pubkey: self.pubkey,
                });
            }
            // Wallet-bound messages mean nothing to the signer.
            Message::SpendResponse { .. }
            | Message::Pong { .. }
            | Message::IdentityResponse { .. } => {}
        }
    }

    fn refuse(&mut self, request_id: u32, out: &mut Vec<SignerOutput>) {
        if self.respond(request_id, Decision::Reject(RejectReason::Unsupported), out) {
            self.state = State::Sending;
        } else {
            out.push(SignerOutput::LinkBusy { request_id });
        }
    }

    /// A user event. Anything that does not match the state and the request
    /// in hand changes nothing.
    pub fn on_user(&mut self, event: UserEvent) -> Vec<SignerOutput> {
        let mut out = Vec::new();
        let Some(pending) = self.pending.as_ref() else {
            return out;
        };
        let (rid, digest) = (pending.request_id, pending.digest);
        match (self.state, event) {
            (
                State::Displaying,
                UserEvent::Shown {
                    request_id,
                    digest: d,
                },
            ) if request_id == rid && d == digest => {
                self.state = State::AwaitingConfirm;
            }
            (
                State::AwaitingConfirm,
                UserEvent::Confirm {
                    request_id,
                    digest: d,
                },
            ) if request_id == rid && d == digest => {
                // Nothing is signed unless the response can be released.
                if !self.slot_free() {
                    out.push(SignerOutput::LinkBusy { request_id: rid });
                    return out;
                }
                self.state = State::Signing;
                let released = match self.sign() {
                    Some((signed, made)) => {
                        let sent = self.respond(rid, Decision::Approve(signed), &mut out);
                        if sent {
                            self.signatures += made;
                        }
                        sent
                    }
                    None => false,
                };
                if !released {
                    // Signing or encoding failed: the signed PSBT is dropped
                    // and the wallet is told. The slot checked above is free.
                    self.respond(rid, Decision::Reject(RejectReason::Internal), &mut out);
                }
                self.pending = None;
                self.state = State::Sending;
            }
            (State::Displaying | State::AwaitingConfirm, UserEvent::Reject { request_id })
                if request_id == rid =>
            {
                if self.respond(rid, Decision::Reject(RejectReason::User), &mut out) {
                    self.pending = None;
                    self.state = State::Sending;
                } else {
                    out.push(SignerOutput::LinkBusy { request_id: rid });
                }
            }
            _ => {}
        }
        out
    }

    /// The v1 policy checks. Returns the parsed PSBT and each input's amount.
    fn check(&self, request_id: u32, bytes: &[u8]) -> Result<Pending, PolicyError> {
        let psbt = Psbt::parse(bytes).map_err(PolicyError::Parse)?;
        let allowed_global = [
            PSBT_GLOBAL_UNSIGNED_TX,
            PSBT_GLOBAL_XPUB,
            PSBT_GLOBAL_VERSION,
        ];
        if psbt
            .global
            .iter()
            .any(|p| !allowed_global.contains(&p.key_type))
        {
            return Err(PolicyError::UnsupportedField);
        }
        let tx = &psbt.tx;
        if tx.inputs.is_empty() {
            return Err(PolicyError::NoInputs);
        }
        if tx.outputs.is_empty() {
            return Err(PolicyError::NoOutputs);
        }
        if tx.inputs.len() > MAX_INPUTS || tx.outputs.len() > MAX_OUTPUTS {
            return Err(PolicyError::TooMany);
        }
        let allowed_in = [
            PSBT_IN_NON_WITNESS_UTXO,
            PSBT_IN_WITNESS_UTXO,
            PSBT_IN_SIGHASH_TYPE,
            PSBT_IN_BIP32_DERIVATION,
        ];
        let mut ours = alloc::vec![0x00, 0x14];
        ours.extend_from_slice(&self.pkh);
        let mut amounts = Vec::with_capacity(tx.inputs.len());
        for (i, input) in tx.inputs.iter().enumerate() {
            if tx.inputs[..i]
                .iter()
                .any(|o| o.prev_txid == input.prev_txid && o.vout == input.vout)
            {
                return Err(PolicyError::DuplicateInput);
            }
            let map = psbt.inputs.get(i).ok_or(PolicyError::MissingUtxo)?;
            if map.iter().any(|p| !allowed_in.contains(&p.key_type)) {
                return Err(PolicyError::UnsupportedField);
            }
            let witness = psbt
                .input_value(i, PSBT_IN_WITNESS_UTXO)
                .ok_or(PolicyError::MissingUtxo)?;
            let full = psbt
                .input_value(i, PSBT_IN_NON_WITNESS_UTXO)
                .ok_or(PolicyError::MissingUtxo)?;
            let witness = parse_txout(witness).map_err(PolicyError::Parse)?;
            let prev = Tx::parse(full, true).map_err(PolicyError::Parse)?;
            if prev.txid() != input.prev_txid {
                return Err(PolicyError::UtxoMismatch);
            }
            let spent = usize::try_from(input.vout)
                .ok()
                .and_then(|v| prev.outputs.get(v))
                .ok_or(PolicyError::UtxoMismatch)?;
            if *spent != witness {
                return Err(PolicyError::UtxoMismatch);
            }
            if witness.script_pubkey != ours {
                return Err(PolicyError::NotOurs);
            }
            if let Some(v) = psbt.input_value(i, PSBT_IN_SIGHASH_TYPE) {
                let mut b = [0u8; 4];
                b.copy_from_slice(v.get(..4).ok_or(PolicyError::UnsupportedSighash)?);
                if u32::from_le_bytes(b) != SIGHASH_ALL {
                    return Err(PolicyError::UnsupportedSighash);
                }
            }
            amounts.push(witness.value);
        }
        for (o, map) in tx.outputs.iter().zip(psbt.outputs.iter()) {
            if map.iter().any(|p| p.key_type != PSBT_OUT_BIP32_DERIVATION) {
                return Err(PolicyError::UnsupportedField);
            }
            if segwit_v0_address(self.network, &o.script_pubkey).is_none() {
                return Err(PolicyError::UnsupportedOutput);
            }
            if o.value == 0 {
                return Err(PolicyError::ZeroAmount);
            }
        }
        let pending = Pending {
            request_id,
            digest: sha256(bytes),
            psbt,
            amounts,
        };
        Ok(pending)
    }

    fn summarise(&self, p: &Pending) -> Result<Summary, PolicyError> {
        let mut total_in: u64 = 0;
        for a in &p.amounts {
            total_in = total_in.checked_add(*a).ok_or(PolicyError::BadAmounts)?;
        }
        if total_in > MAX_MONEY {
            return Err(PolicyError::BadAmounts);
        }
        let mut total_out: u64 = 0;
        let mut outputs = Vec::with_capacity(p.psbt.tx.outputs.len());
        let mut ours = alloc::vec![0x00, 0x14];
        ours.extend_from_slice(&self.pkh);
        for o in &p.psbt.tx.outputs {
            total_out = total_out
                .checked_add(o.value)
                .ok_or(PolicyError::BadAmounts)?;
            let address = segwit_v0_address(self.network, &o.script_pubkey)
                .ok_or(PolicyError::UnsupportedOutput)?;
            outputs.push(OutputLine {
                address,
                amount: o.value,
                change: o.script_pubkey == ours,
            });
        }
        // `total_out` needs no MAX_MONEY check of its own: it is at most
        // `total_in` (checked below), which is within MAX_MONEY.
        let fee = total_in
            .checked_sub(total_out)
            .ok_or(PolicyError::BadAmounts)?;
        Ok(Summary {
            request_id: p.request_id,
            digest: p.digest,
            inputs: p.psbt.tx.inputs.len(),
            total_in,
            outputs,
            fee,
        })
    }

    /// Sign every input of the pending PSBT; returns the signed PSBT and the
    /// number of signatures, which the caller counts only once the response
    /// is queued. `None` (nothing returned) if any signature fails its own
    /// verification.
    fn sign(&self) -> Option<(Vec<u8>, u64)> {
        let pending = self.pending.as_ref()?;
        let script_code = p2wpkh_script_code(&self.pkh);
        let verifying: &VerifyingKey = self.key.verifying_key();
        let mut psbt = pending.psbt.clone();
        let mut made = 0u64;
        for (i, amount) in pending.amounts.iter().enumerate() {
            let sighash = bip143_sighash_all(&psbt.tx, i, &script_code, *amount)?;
            let sig: Signature = self.key.sign_prehash(&sighash).ok()?;
            let sig = sig.normalize_s();
            verifying.verify_prehash(&sighash, &sig).ok()?;
            let mut value = sig.to_der().as_bytes().to_vec();
            // BIP-143 example: the signature pushed to the witness ends in
            // the sighash type byte (`...01` for SIGHASH_ALL).
            value.push(u8::try_from(SIGHASH_ALL).ok()?);
            let mut key = alloc::vec![u8::try_from(PSBT_IN_PARTIAL_SIG).ok()?];
            key.extend_from_slice(&self.pubkey);
            psbt.inputs.get_mut(i)?.push(Pair {
                key,
                key_type: PSBT_IN_PARTIAL_SIG,
                data_at: 1,
                value,
            });
            made += 1;
        }
        Some((psbt.serialize(), made))
    }
}
