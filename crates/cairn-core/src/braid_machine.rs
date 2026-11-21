//! Braid object exchange over the chunker (specification §10.2 and §10.3).
//!
//! This is the lossless schedule: a header finishes before ciphertext part 1
//! starts, and each object is rebuilt from its data chunks. A MAC or header
//! hash failure halts the session.

use alloc::vec;
use alloc::vec::Vec;
use cairn_chunk::{Chunker, Reassembler};
use cairn_primitives::mlkem768_inc::{
    self, DecapsKey, EncapsState, CT1_LEN, CT2_LEN, EK_VECTOR_LEN, ENCAPS_SEED_LEN, HEADER_LEN,
    KEYGEN_SEED_LEN,
};
use cairn_primitives::{Entropy, SecretBytes};
use zeroize::Zeroize;

use crate::braid::{kdf_ok, Authenticator};
use crate::error::{CoreError, FailureId};
use crate::ratchet::AbsorbQueue;

const HDR: u8 = 0;
const EK: u8 = 1;
const CT1: u8 = 2;
const CT2: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    KeysUnsampled,
    KeysSampled,
    HeaderSent,
    Ct1Received,
    EkSentCt1Received,
    NoHeaderReceived,
    HeaderReceived,
    Ct1Sampled,
    Ct1Acknowledged,
    EkReceivedCt1Sampled,
    Ct2Sampled,
    Halted,
}

pub enum BraidEffect {
    SendChunk(Vec<u8>),
    SendAck { object_id: u16 },
    Halt(FailureId),
}

pub struct Braid {
    ek_sender: bool,
    phase: Phase,
    epoch: u64,
    auth: Authenticator,
    payload_len: usize,
    sending: Option<Chunker>,
    sent: u8,
    incoming: Reassembler,
    header: Option<[u8; HEADER_LEN]>,
    vector: Option<[u8; EK_VECTOR_LEN]>,
    ct1: Option<[u8; CT1_LEN]>,
    dk: Option<DecapsKey>,
    encaps: Option<EncapsState>,
    output_ready: bool,
}

impl Braid {
    pub fn ek_sender(
        epoch: u64,
        b_init: &SecretBytes<32>,
        payload_len: usize,
    ) -> Result<Self, CoreError> {
        Self::new(true, Phase::KeysUnsampled, epoch, b_init, payload_len)
    }

    pub fn ek_receiver(
        epoch: u64,
        b_init: &SecretBytes<32>,
        payload_len: usize,
    ) -> Result<Self, CoreError> {
        Self::new(false, Phase::NoHeaderReceived, epoch, b_init, payload_len)
    }

    fn new(
        ek_sender: bool,
        phase: Phase,
        epoch: u64,
        b_init: &SecretBytes<32>,
        payload_len: usize,
    ) -> Result<Self, CoreError> {
        Ok(Self {
            ek_sender,
            phase,
            epoch,
            auth: Authenticator::init(epoch, b_init)?,
            payload_len,
            sending: None,
            sent: 0,
            incoming: Reassembler::new(4),
            header: None,
            vector: None,
            ct1: None,
            dk: None,
            encaps: None,
            output_ready: false,
        })
    }

    pub fn object_id(epoch: u64, kind: u8) -> u16 {
        let wrapped = u16::try_from(epoch & 0x3fff).unwrap_or(0);
        wrapped.saturating_mul(4).saturating_add(u16::from(kind))
    }

    pub fn due<E: Entropy>(
        &mut self,
        rng: Option<&mut E>,
        queue: &mut AbsorbQueue,
    ) -> Result<Vec<BraidEffect>, CoreError> {
        if self.phase == Phase::Halted {
            return Ok(vec![BraidEffect::Halt(FailureId::M10)]);
        }
        if self.phase != Phase::KeysUnsampled {
            return Ok(Vec::new());
        }
        let Some(rng) = rng else {
            return Ok(Vec::new());
        };
        let seed: SecretBytes<KEYGEN_SEED_LEN> = draw(rng)?;
        let (dk, header, vector) = mlkem768_inc::keygen_derand(&seed).map_err(CoreError::Prim)?;
        let mac = self.auth.mac_hdr(self.epoch, &header)?;
        let mut object = Vec::with_capacity(HEADER_LEN + 32);
        object.extend_from_slice(&header);
        object.extend_from_slice(&mac);
        self.sent = 0;
        self.sending = Some(self.chunker(HDR, &object)?);
        self.dk = Some(dk);
        self.vector = Some(vector);
        self.header = Some(header);
        self.phase = Phase::KeysSampled;
        let _ = queue;
        Ok(Vec::new())
    }

    pub fn slot(&mut self) -> Result<Vec<BraidEffect>, CoreError> {
        if self.phase == Phase::Halted {
            return Ok(vec![BraidEffect::Halt(FailureId::M10)]);
        }
        let Some(chunker) = self.sending.as_mut() else {
            return Ok(Vec::new());
        };
        if self.sent >= chunker.k() {
            return Ok(Vec::new());
        }
        match chunker.next_chunk() {
            Some(chunk) => {
                self.sent = self.sent.saturating_add(1);
                Ok(vec![BraidEffect::SendChunk(chunk)])
            }
            None => Ok(Vec::new()),
        }
    }

    pub fn chunk<E: Entropy>(
        &mut self,
        bytes: &[u8],
        queue: &mut AbsorbQueue,
        rng: Option<&mut E>,
    ) -> Result<Vec<BraidEffect>, CoreError> {
        if self.phase == Phase::Halted {
            return Ok(vec![BraidEffect::Halt(FailureId::M10)]);
        }
        if bytes.len() < 4 {
            return Ok(Vec::new());
        }
        let object_id = u16::from_be_bytes([bytes[0], bytes[1]]);
        let index = bytes[3];
        let kind = u8::try_from(object_id % 4).unwrap_or(0);
        if index == 0 {
            self.on_first_chunk(kind)?;
        }
        let finished = self
            .incoming
            .push(bytes)
            .map_err(|_| CoreError::Reject(FailureId::B01))?;
        let Some((_, object)) = finished else {
            return Ok(Vec::new());
        };
        self.on_complete(kind, &object, queue, rng)
    }

    pub fn ack<E: Entropy>(
        &mut self,
        object_id: u16,
        queue: &mut AbsorbQueue,
        rng: Option<&mut E>,
    ) -> Result<Vec<BraidEffect>, CoreError> {
        if self.phase == Phase::Halted {
            return Ok(vec![BraidEffect::Halt(FailureId::M10)]);
        }
        let kind = u8::try_from(object_id % 4).unwrap_or(0);
        if kind == CT1 && matches!(self.phase, Phase::Ct1Sampled | Phase::EkReceivedCt1Sampled) {
            self.sending = None;
            if self.phase == Phase::EkReceivedCt1Sampled {
                return self.finish_encaps(queue);
            }
            self.phase = Phase::Ct1Acknowledged;
            return Ok(Vec::new());
        }
        if kind == CT2 && self.phase == Phase::Ct2Sampled {
            queue.confirm(self.epoch);
            self.epoch = self.epoch.saturating_add(1);
            self.phase = Phase::KeysUnsampled;
            self.sending = None;
            let _ = rng;
            return Ok(Vec::new());
        }
        Ok(Vec::new())
    }

    fn on_first_chunk(&mut self, kind: u8) -> Result<(), CoreError> {
        if self.ek_sender && self.phase == Phase::KeysSampled && kind == CT1 {
            let vector = self.vector.ok_or(CoreError::Halted)?;
            self.sent = 0;
            self.sending = Some(self.chunker(EK, &vector)?);
            self.phase = Phase::HeaderSent;
        }
        if self.ek_sender
            && matches!(self.phase, Phase::Ct1Received | Phase::HeaderSent)
            && kind == CT2
        {
            self.sending = None;
            if self.phase == Phase::Ct1Received {
                self.phase = Phase::EkSentCt1Received;
            }
        }
        Ok(())
    }

    fn on_complete<E: Entropy>(
        &mut self,
        kind: u8,
        object: &[u8],
        queue: &mut AbsorbQueue,
        rng: Option<&mut E>,
    ) -> Result<Vec<BraidEffect>, CoreError> {
        if self.ek_sender {
            return self.sender_complete(kind, object, queue);
        }
        self.receiver_complete(kind, object, queue, rng)
    }

    fn sender_complete(
        &mut self,
        kind: u8,
        object: &[u8],
        queue: &mut AbsorbQueue,
    ) -> Result<Vec<BraidEffect>, CoreError> {
        if kind == CT1 {
            let ct1 = as_array::<CT1_LEN>(object).ok_or(CoreError::Reject(FailureId::B01))?;
            self.ct1 = Some(ct1);
            self.phase = Phase::Ct1Received;
            return Ok(vec![BraidEffect::SendAck {
                object_id: Self::object_id(self.epoch, CT1),
            }]);
        }
        if kind == CT2 && object.len() == CT2_LEN + 32 {
            let ct2: [u8; CT2_LEN] = object[..CT2_LEN].try_into().unwrap_or([0; CT2_LEN]);
            let mac = &object[CT2_LEN..];
            let ct1 = self.ct1.ok_or(CoreError::Halted)?;
            let dk = self.dk.take().ok_or(CoreError::Halted)?;
            let ss = mlkem768_inc::decaps(&dk, &ct1, &ct2);
            let key = kdf_ok(&ss, self.epoch)?;
            let mut trial = self.auth.clone_keys()?;
            trial.update(self.epoch, &key)?;
            let mut ct = Vec::with_capacity(CT1_LEN + CT2_LEN);
            ct.extend_from_slice(&ct1);
            ct.extend_from_slice(&ct2);
            if trial.verify_ct(self.epoch, &ct, mac).is_err() {
                self.phase = Phase::Halted;
                return Ok(vec![BraidEffect::Halt(FailureId::B04)]);
            }
            self.auth = trial;
            queue
                .push(self.epoch, SecretBytes::new(*key.expose()), true)
                .map_err(|_| CoreError::Halted)?;
            self.phase = Phase::NoHeaderReceived;
            self.ek_sender = false;
            self.epoch = self.epoch.saturating_add(1);
            self.output_ready = true;
            return Ok(vec![BraidEffect::SendAck {
                object_id: Self::object_id(self.epoch - 1, CT2),
            }]);
        }
        Ok(Vec::new())
    }

    fn receiver_complete<E: Entropy>(
        &mut self,
        kind: u8,
        object: &[u8],
        queue: &mut AbsorbQueue,
        rng: Option<&mut E>,
    ) -> Result<Vec<BraidEffect>, CoreError> {
        if kind == HDR && object.len() == HEADER_LEN + 32 {
            let header: [u8; HEADER_LEN] =
                object[..HEADER_LEN].try_into().unwrap_or([0; HEADER_LEN]);
            let mac = &object[HEADER_LEN..];
            if self.auth.verify_hdr(self.epoch, &header, mac).is_err() {
                self.phase = Phase::Halted;
                return Ok(vec![BraidEffect::Halt(FailureId::B02)]);
            }
            self.header = Some(header);
            self.phase = Phase::HeaderReceived;
            return self.start_ct1(queue, rng);
        }
        if kind == EK {
            let vector =
                as_array::<EK_VECTOR_LEN>(object).ok_or(CoreError::Reject(FailureId::B01))?;
            let header = self.header.ok_or(CoreError::Halted)?;
            if mlkem768_inc::validate_ek(&header, &vector).is_err() {
                self.phase = Phase::Halted;
                return Ok(vec![BraidEffect::Halt(FailureId::B03)]);
            }
            self.vector = Some(vector);
            if self.phase == Phase::Ct1Acknowledged {
                return self.finish_encaps(queue);
            }
            self.phase = Phase::EkReceivedCt1Sampled;
        }
        Ok(Vec::new())
    }

    fn start_ct1<E: Entropy>(
        &mut self,
        queue: &mut AbsorbQueue,
        rng: Option<&mut E>,
    ) -> Result<Vec<BraidEffect>, CoreError> {
        let Some(rng) = rng else {
            return Ok(Vec::new());
        };
        let header = self.header.ok_or(CoreError::Halted)?;
        let m: SecretBytes<ENCAPS_SEED_LEN> = draw(rng)?;
        let (ct1, state, ss) =
            mlkem768_inc::encaps1_derand(&header, &m).map_err(CoreError::Prim)?;
        let key = kdf_ok(&ss, self.epoch)?;
        self.auth.update(self.epoch, &key)?;
        queue
            .push(self.epoch, key, false)
            .map_err(|_| CoreError::Halted)?;
        self.encaps = Some(state);
        self.ct1 = Some(ct1);
        self.sent = 0;
        self.sending = Some(self.chunker(CT1, &ct1)?);
        self.phase = Phase::Ct1Sampled;
        Ok(Vec::new())
    }

    fn finish_encaps(&mut self, _queue: &mut AbsorbQueue) -> Result<Vec<BraidEffect>, CoreError> {
        let header = self.header.ok_or(CoreError::Halted)?;
        let vector = self.vector.ok_or(CoreError::Halted)?;
        let state = self.encaps.take().ok_or(CoreError::Halted)?;
        let ct2 = mlkem768_inc::encaps2(&state, &header, &vector)
            .map_err(|_| CoreError::Reject(FailureId::B03))?;
        let ct1 = self.ct1.ok_or(CoreError::Halted)?;
        let mut ct = Vec::with_capacity(CT1_LEN + CT2_LEN);
        ct.extend_from_slice(&ct1);
        ct.extend_from_slice(&ct2);
        let mac = self.auth.mac_ct(self.epoch, &ct)?;
        let mut object = Vec::with_capacity(CT2_LEN + 32);
        object.extend_from_slice(&ct2);
        object.extend_from_slice(&mac);
        self.sent = 0;
        self.sending = Some(self.chunker(CT2, &object)?);
        self.phase = Phase::Ct2Sampled;
        Ok(Vec::new())
    }

    fn chunker(&self, kind: u8, object: &[u8]) -> Result<Chunker, CoreError> {
        Chunker::new(Self::object_id(self.epoch, kind), object, self.payload_len)
            .map_err(|_| CoreError::Reject(FailureId::B01))
    }
}

fn as_array<const N: usize>(bytes: &[u8]) -> Option<[u8; N]> {
    bytes.try_into().ok()
}

fn draw<E: Entropy, const N: usize>(rng: &mut E) -> Result<SecretBytes<N>, CoreError> {
    let mut raw = [0u8; N];
    rng.fill(&mut raw).map_err(CoreError::Prim)?;
    let secret = SecretBytes::new(raw);
    raw.zeroize();
    Ok(secret)
}
