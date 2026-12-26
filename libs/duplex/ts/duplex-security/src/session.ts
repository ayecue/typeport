import { concatBytes } from '@noble/hashes/utils.js';
import { CORE } from '@typeport/duplex-core';
import { ReceiveOutcomeKind, type ReceiveOutcome, type RecordSecurity } from '@typeport/duplex-transport';
import { BinaryReader } from '@typeport/typecast-binary';

import { KEY_LENGTH } from './crypto/node.js';
import { CryptoProvider } from './crypto/provider.js';
import { EntropyUnavailable } from './entropy.js';
import { Handshake, SIGNATURE_LENGTH, StepKind, type HandshakeOutcome } from './handshake/exchange.js';
import { SecurityRole, type SecurityOptions } from './handshake/options.js';
import { KeyPair } from './noise/keys.js';

const PROLOGUE = new TextEncoder().encode('duplex');
const BATCH_CONTEXT = new TextEncoder().encode('duplex batch');
const HANDSHAKE_HEADER_LENGTH = 2;
const NO_SLICES = 0;

enum SecureSessionStateKind {
  Handshake,
  Ready,
  Failure
}

type SecureSessionState =
  | { readonly kind: SecureSessionStateKind.Handshake; readonly handshake: Handshake }
  | { readonly kind: SecureSessionStateKind.Ready; readonly outcome: HandshakeOutcome }
  | { readonly kind: SecureSessionStateKind.Failure };

const NOTHING: ReceiveOutcome = { kind: ReceiveOutcomeKind.NoOutput };
const FAILURE: ReceiveOutcome = { kind: ReceiveOutcomeKind.Failure };

export class SecureSession implements RecordSecurity {
  readonly #options: SecurityOptions;
  #state: SecureSessionState;

  constructor(options: SecurityOptions) {
    this.#options = options;

    const staticKey = new KeyPair(SecureSession.#createRandomKey(options));
    const ephemeralKey = new KeyPair(SecureSession.#createRandomKey(options));
    const handshake = new Handshake(options, concatBytes(PROLOGUE, Uint8Array.of(CORE.major)), staticKey, ephemeralKey);

    this.#state = { kind: SecureSessionStateKind.Handshake, handshake };
  }

  static #createRandomKey({ fillRandomBytes }: SecurityOptions): Uint8Array {
    const key = new Uint8Array(KEY_LENGTH);

    if (fillRandomBytes !== undefined) {
      fillRandomBytes(key);

      return key;
    }

    const crypto = globalThis.crypto as Crypto | undefined;

    if (crypto?.getRandomValues === undefined) throw new EntropyUnavailable();

    return crypto.getRandomValues(key);
  }

  startHandshake(): Uint8Array | undefined {
    if (this.#options.role !== SecurityRole.Initiator || this.#state.kind !== SecureSessionStateKind.Handshake)
      return undefined;

    return SecureSession.#createHandshakeBatch(this.#state.handshake.start());
  }

  get isReady(): boolean {
    return this.#state.kind === SecureSessionStateKind.Ready;
  }

  seal(batch: Uint8Array): Uint8Array | undefined {
    if (this.#state.kind !== SecureSessionStateKind.Ready) return undefined;

    const { outcome } = this.#state;
    const headerLength = SecureSession.#measureHeader(batch);

    if (headerLength === undefined) return undefined;

    const header = batch.subarray(0, headerLength);
    const sealedBatch = outcome.sendCipher.encrypt(header, batch.subarray(headerLength), header);
    const { identity } = this.#options;

    if (!outcome.signsBatches) return sealedBatch;
    if (identity === undefined) return undefined;

    return concatBytes(sealedBatch, CryptoProvider.resolve().sign(concatBytes(BATCH_CONTEXT, sealedBatch), identity));
  }

  unseal(sealedBatch: Uint8Array): ReceiveOutcome {
    try {
      return this.#unsealOrThrow(sealedBatch);
    } catch {
      return this.#enterFailure();
    }
  }

  #unsealOrThrow(sealedBatch: Uint8Array): ReceiveOutcome {
    const headerLength = SecureSession.#measureHeader(sealedBatch);

    if (headerLength === undefined) return NOTHING;
    if (headerLength === HANDSHAKE_HEADER_LENGTH && sealedBatch[1] === NO_SLICES)
      return this.#readHandshake(sealedBatch.subarray(headerLength));
    if (this.#state.kind !== SecureSessionStateKind.Ready) return NOTHING;

    const { outcome } = this.#state;
    let end = sealedBatch.length;

    if (outcome.signsBatches) {
      end -= SIGNATURE_LENGTH;

      const remote = outcome.remoteIdentity;

      if (remote === undefined || end < headerLength) return this.#enterFailure();

      const signatureInput = concatBytes(BATCH_CONTEXT, sealedBatch.subarray(0, end));

      if (!CryptoProvider.resolve().verify(sealedBatch.subarray(end), signatureInput, remote))
        return this.#enterFailure();
    }

    const header = sealedBatch.subarray(0, headerLength);
    const batch = outcome.receiveCipher.decrypt(header, sealedBatch.subarray(headerLength, end), header);

    return batch === undefined ? this.#enterFailure() : { kind: ReceiveOutcomeKind.Batch, batch };
  }

  #readHandshake(message: Uint8Array): ReceiveOutcome {
    if (this.#state.kind !== SecureSessionStateKind.Handshake) return NOTHING;

    const step = this.#state.handshake.readMessage(message);

    if (step.kind === StepKind.Complete) this.#state = { kind: SecureSessionStateKind.Ready, outcome: step.outcome };

    return step.message === undefined
      ? NOTHING
      : { kind: ReceiveOutcomeKind.Reply, reply: SecureSession.#createHandshakeBatch(step.message) };
  }

  #enterFailure(): ReceiveOutcome {
    this.#state = { kind: SecureSessionStateKind.Failure };

    return FAILURE;
  }

  static #createHandshakeBatch(message: Uint8Array): Uint8Array {
    return concatBytes(Uint8Array.of(CORE.major, NO_SLICES), message);
  }

  static #measureHeader(batch: Uint8Array): number | undefined {
    return batch.length < 1 ? undefined : BinaryReader.findVaruintEnd(batch, 1);
  }
}
