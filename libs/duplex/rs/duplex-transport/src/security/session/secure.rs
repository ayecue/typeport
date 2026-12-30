use typecast_binary::BinaryReader;

use super::state::State;
use super::{ReceiveOutcome, SecuritySession};
use crate::frame::CORE_MAJOR;
use crate::security::handshake::{Handshake, HandshakeRefusal, SIGNATURE_LEN, Step};
use crate::security::noise::KEY_LEN;
use crate::security::{EntropyUnavailable, Identity, Security, SecurityRole};

const PROLOGUE: &[u8] = b"duplex";
const BATCH_CONTEXT: &[u8] = b"duplex batch";
const NO_SLICES: u8 = 0;

pub(crate) struct SecureSession {
    security: Security,
    state: State,
}

impl SecureSession {
    pub(crate) fn new(security: Security) -> Result<(Self, Option<Vec<u8>>), EntropyUnavailable> {
        let key = || {
            let mut key = [0; KEY_LEN];

            security.fill_entropy(&mut key).map(|()| key)
        };
        let (static_key, ephemeral) = (key()?, key()?);
        let prologue = [PROLOGUE, &[CORE_MAJOR]].concat();
        let role = security.role();
        let mut handshake = Handshake::new(role, &prologue, static_key, ephemeral);
        let first = (role == SecurityRole::Initiator)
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
            let identity = self.security.identity()?;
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

    /// Ignores core major 0, which is not a valid version.
    pub(crate) fn find_foreign_core(envelope: &[u8]) -> Option<u8> {
        match envelope {
            [core, NO_SLICES, ..] if *core != 0 && *core != CORE_MAJOR => Some(*core),
            _ => None,
        }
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

impl SecuritySession for SecureSession {
    fn is_ready(&self) -> bool {
        Self::is_ready(self)
    }

    fn seal(&mut self, bytes: &mut Vec<u8>, start: usize) -> Option<()> {
        Self::seal(self, bytes, start)
    }

    fn receive(&mut self, envelope: &[u8]) -> ReceiveOutcome {
        Self::receive(self, envelope)
    }
}
