import { Security, SecurityRole } from '@typeport/duplex-security';
import { ReceiveOutcomeKind, type RecordSecurity } from '@typeport/duplex-transport';
import { expect, test } from 'vitest';

const INITIATOR_IDENTITY = new Uint8Array(32).fill(1);
const RESPONDER_IDENTITY = new Uint8Array(32).fill(2);
const CORE_MAJOR = 1;
const SLICE_COUNT = 1;

function createSecurity(role: SecurityRole, identity: Uint8Array, peer: Uint8Array, signBatches: boolean): Security {
  const verify = Security.createPinnedKeyVerifier([Security.derivePublicKey(peer)]);

  return new Security({ role, identity, verify, signBatches });
}

class SessionPair {
  readonly #initiator: Security;
  readonly #responder: Security;

  constructor(signBatches: boolean) {
    this.#initiator = createSecurity(SecurityRole.Initiator, INITIATOR_IDENTITY, RESPONDER_IDENTITY, signBatches);
    this.#responder = createSecurity(SecurityRole.Responder, RESPONDER_IDENTITY, INITIATOR_IDENTITY, signBatches);
  }

  connect(): { sender: RecordSecurity; receiver: RecordSecurity } {
    const sender = this.#initiator.createSession();
    const receiver = this.#responder.createSession();
    let message = sender.startHandshake();
    let recipient = receiver;

    while (message !== undefined) {
      const outcome = recipient.unseal(message);

      message = outcome.kind === ReceiveOutcomeKind.Reply ? outcome.reply : undefined;
      recipient = recipient === receiver ? sender : receiver;
    }

    if (!sender.isReady || !receiver.isReady) throw new Error('incomplete handshake');

    return { sender, receiver };
  }
}

test('should complete a handshake', async ({ bench }) => {
  const sessions = new SessionPair(false);

  await bench('Noise', () => {
    sessions.connect();
  }).run();
});

test.for([32, 1024, 64 * 1024])('should seal and unseal a batch of %i bytes', async (bytes, { bench }) => {
  const batch = new Uint8Array(bytes).fill(3);

  batch.set([CORE_MAJOR, SLICE_COUNT]);

  const createExchange = (signBatches: boolean) => {
    const { sender, receiver } = new SessionPair(signBatches).connect();

    return () => {
      const outcome = receiver.unseal(sender.seal(batch)!);

      if (outcome.kind !== ReceiveOutcomeKind.Batch) throw new Error('failed to unseal the batch');

      return outcome.batch;
    };
  };

  const exchange = createExchange(false);
  const exchangeSigned = createExchange(true);

  expect(exchange()).toEqual(batch);
  expect(exchangeSigned()).toEqual(batch);

  await bench.compare(
    bench('authenticated session', () => {
      exchange();
    }),
    bench('signed batches', () => {
      exchangeSigned();
    })
  );
});
