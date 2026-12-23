mod cipher;
mod handshake;
mod noise;

use handshake::{Handshake, HandshakeOutcome, HandshakeRefusal, SIGNATURE_LEN, Step};
use noise::KEY_LEN;
use typecast_binary::BinaryReader;

use crate::frame::CORE_MAJOR;
use crate::protocol::SecurityLevel;

const PROLOGUE: &[u8] = b"duplex";
const BATCH_CONTEXT: &[u8] = b"duplex batch";
const NO_SLICES: u8 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityRole {
    Initiator,
    Responder,
}

pub struct Identity(ed25519_dalek::SigningKey);

pub struct Security {
    role: SecurityRole,
    identity: Option<Identity>,
    sign_batches: bool,
    verify: Option<VerifyFn>,
    entropy: Entropy,
}

type VerifyFn = Box<dyn Fn(&[u8; KEY_LEN]) -> bool>;

type Entropy = Box<dyn Fn(&mut [u8]) -> Result<(), EntropyUnavailable>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntropyUnavailable;

impl Security {
    #[must_use]
    pub fn new(role: SecurityRole) -> Self {
        Self {
            role,
            identity: None,
            sign_batches: false,
            verify: None,
            entropy: Box::new(|bytes| getrandom::fill(bytes).map_err(|_| EntropyUnavailable)),
        }
    }

    /// Use only for tests.
    #[must_use]
    pub fn with_entropy(
        mut self,
        entropy: impl Fn(&mut [u8]) -> Result<(), EntropyUnavailable> + 'static,
    ) -> Self {
        self.entropy = Box::new(entropy);

        self
    }

    #[must_use]
    pub fn with_identity(mut self, secret: [u8; KEY_LEN]) -> Self {
        self.identity = Some(Identity::from_secret(secret));

        self
    }

    #[must_use]
    pub fn with_verifier(mut self, verify: impl Fn(&[u8; KEY_LEN]) -> bool + 'static) -> Self {
        self.verify = Some(Box::new(verify));

        self
    }

    #[must_use]
    pub fn with_pinned_keys(self, keys: Vec<[u8; KEY_LEN]>) -> Self {
        self.with_verifier(move |key| keys.contains(key))
    }

    #[must_use]
    /// Both peers must enable signing.
    pub fn with_batch_signatures(mut self) -> Self {
        self.sign_batches = true;

        self
    }

    #[must_use]
    pub fn level(&self) -> SecurityLevel {
        if self.verify.is_some() {
            SecurityLevel::Authentication
        } else {
            SecurityLevel::Encryption
        }
    }

    #[must_use]
    pub fn signs_batches(&self) -> bool {
        self.sign_batches
    }

    #[must_use]
    pub fn derive_public_key(secret: [u8; KEY_LEN]) -> [u8; KEY_LEN] {
        ed25519_dalek::SigningKey::from_bytes(&secret)
            .verifying_key()
            .to_bytes()
    }
}

pub(crate) enum ReceiveOutcome {
    Batch(Vec<u8>),
    Reply(Vec<u8>),
    NoOutput,
    Failure,
}

enum State {
    Handshake(Box<Handshake>),
    Ready(Box<HandshakeOutcome>),
    Failure,
}

pub(crate) struct SecureSession {
    security: Security,
    state: State,
}

impl SecureSession {
    pub(crate) fn new(security: Security) -> Result<(Self, Option<Vec<u8>>), EntropyUnavailable> {
        let key = || {
            let mut key = [0; KEY_LEN];

            (security.entropy)(&mut key).map(|()| key)
        };
        let (static_key, ephemeral) = (key()?, key()?);
        let prologue = [PROLOGUE, &[CORE_MAJOR]].concat();
        let mut handshake = Handshake::new(security.role, &prologue, static_key, ephemeral);
        let first = (security.role == SecurityRole::Initiator)
            .then(|| Self::create_handshake_batch(&handshake.start()));
        let secure = Self {
            security,
            state: State::Handshake(Box::new(handshake)),
        };

        Ok((secure, first))
    }

    pub(crate) fn is_ready(&self) -> bool {
        matches!(self.state, State::Ready(_))
    }

    /// Returns `None` before the handshake completes, or for a malformed header.
    pub(crate) fn seal(&mut self, bytes: &mut Vec<u8>, start: usize) -> Option<()> {
        let State::Ready(outcome) = &mut self.state else {
            return None;
        };
        let header = Self::measure_header(&bytes[start..])?;
        let (header, body) = bytes[start..].split_at_mut(header);

        if let Some(tag) = outcome.send_cipher.seal(header, body) {
            bytes.extend_from_slice(&tag);
        }
        if outcome.signs_batches {
            let identity = self.security.identity.as_ref()?;
            let signature = identity.sign(&[BATCH_CONTEXT, &bytes[start..]].concat());

            bytes.extend_from_slice(&signature);
        }

        Some(())
    }

    pub(crate) fn receive(&mut self, envelope: &[u8]) -> ReceiveOutcome {
        let Some(header) = Self::measure_header(envelope) else {
            return ReceiveOutcome::NoOutput;
        };

        if envelope[header - 1] == NO_SLICES && header == 2 {
            return self.read_handshake(&envelope[header..]);
        }

        let State::Ready(outcome) = &mut self.state else {
            return ReceiveOutcome::NoOutput;
        };
        let mut end = envelope.len();

        if outcome.signs_batches {
            let Some(remote) = &outcome.remote else {
                return self.fail();
            };
            let Some(split) = envelope.len().checked_sub(SIGNATURE_LEN) else {
                return self.fail();
            };
            let signature_input = [BATCH_CONTEXT, &envelope[..split]].concat();

            if split < header || !Identity::verifies(remote, &signature_input, &envelope[split..]) {
                return self.fail();
            }

            end = split;
        }

        let mut batch = envelope[..end].to_vec();
        let (ad, body) = batch.split_at_mut(header);

        match outcome.receive_cipher.open(ad, body) {
            Some(length) => {
                batch.truncate(header + length);

                ReceiveOutcome::Batch(batch)
            }
            None => self.fail(),
        }
    }

    fn read_handshake(&mut self, message: &[u8]) -> ReceiveOutcome {
        let State::Handshake(handshake) = &mut self.state else {
            return ReceiveOutcome::NoOutput;
        };

        match handshake.read(&self.security, message) {
            Ok(Step::Send(reply)) => ReceiveOutcome::Reply(Self::create_handshake_batch(&reply)),
            Ok(Step::Complete(reply, outcome)) => {
                self.state = State::Ready(outcome);

                reply.map_or(ReceiveOutcome::NoOutput, |reply| {
                    ReceiveOutcome::Reply(Self::create_handshake_batch(&reply))
                })
            }
            Err(HandshakeRefusal::Invalid | HandshakeRefusal::UnknownIdentity) => self.fail(),
        }
    }

    fn fail(&mut self) -> ReceiveOutcome {
        self.state = State::Failure;

        ReceiveOutcome::Failure
    }

    fn create_handshake_batch(message: &[u8]) -> Vec<u8> {
        [&[CORE_MAJOR, NO_SLICES], message].concat()
    }

    fn measure_header(batch: &[u8]) -> Option<usize> {
        let mut reader = BinaryReader::new(batch.get(1..)?);

        reader.read_u32().ok()?;

        Some(1 + reader.position())
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
