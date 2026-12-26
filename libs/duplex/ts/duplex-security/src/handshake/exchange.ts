import { concatBytes } from '@noble/hashes/utils.js';

import { KEY_LENGTH, TAG_LENGTH } from '../crypto/node.js';
import { CryptoProvider } from '../crypto/provider.js';
import type { CipherState } from '../noise/cipher.js';
import type { KeyPair } from '../noise/keys.js';
import { SymmetricState } from '../noise/symmetric.js';
import { SecurityRole, type SecurityOptions } from './options.js';
import { Refusal } from './refusal.js';

export const SIGNATURE_LENGTH = 64;

const ENCRYPTED_KEY_LENGTH = KEY_LENGTH + TAG_LENGTH;
const IDENTITY_FLAG = 0b01;
const SIGNS_BATCHES = 0b10;
const HANDSHAKE_FLAGS = IDENTITY_FLAG | SIGNS_BATCHES;
const IDENTITY_CONTEXT = new TextEncoder().encode('duplex identity');
const NO_BYTES = new Uint8Array(0);

export interface HandshakeOutcome {
  readonly sendCipher: CipherState;
  readonly receiveCipher: CipherState;
  readonly remoteIdentity: Uint8Array | undefined;
  readonly signsBatches: boolean;
}

export enum StepKind {
  Send,
  Complete
}

export type Step =
  | { readonly kind: StepKind.Send; readonly message: Uint8Array }
  | { readonly kind: StepKind.Complete; readonly message: Uint8Array | undefined; readonly outcome: HandshakeOutcome };

export class Handshake {
  readonly #state: SymmetricState;
  readonly #options: SecurityOptions;
  readonly #staticKey: KeyPair;
  readonly #ephemeralKey: KeyPair;
  #turn = 0;

  constructor(options: SecurityOptions, prologue: Uint8Array, staticKey: KeyPair, ephemeralKey: KeyPair) {
    this.#state = new SymmetricState(prologue);
    this.#options = options;
    this.#staticKey = staticKey;
    this.#ephemeralKey = ephemeralKey;
  }

  start(): Uint8Array {
    const ephemeral = this.#ephemeralKey.publicKey;

    this.#state.mixHash(ephemeral);
    this.#turn = 1;

    return concatBytes(ephemeral, this.#state.encryptAndHash(NO_BYTES));
  }

  readMessage(message: Uint8Array): Step {
    const { role } = this.#options;

    if (role === SecurityRole.Responder && this.#turn === 0) return this.#readInitiatorEphemeral(message);
    if (role === SecurityRole.Initiator && this.#turn === 1) return this.#readResponderKeys(message);
    if (role === SecurityRole.Responder && this.#turn === 2) return this.#readInitiatorStatic(message);
    throw new Refusal('a message out of turn');
  }

  #readInitiatorEphemeral(message: Uint8Array): Step {
    const state = this.#state;
    const remoteEphemeral = Handshake.#readKey(message);

    state.mixHash(remoteEphemeral);
    Handshake.#requirePlaintext(state.decryptAndHash(message.subarray(KEY_LENGTH)));

    const ephemeral = this.#ephemeralKey.publicKey;

    state.mixHash(ephemeral);
    state.mixKey(this.#ephemeralKey.getSharedSecret(remoteEphemeral));

    const encryptedStatic = state.encryptAndHash(this.#staticKey.publicKey);

    state.mixKey(this.#staticKey.getSharedSecret(remoteEphemeral));

    const identityPayload = state.encryptAndHash(this.#buildIdentityPayload());

    this.#turn = 2;

    return { kind: StepKind.Send, message: concatBytes(ephemeral, encryptedStatic, identityPayload) };
  }

  #readResponderKeys(message: Uint8Array): Step {
    const state = this.#state;
    const remoteEphemeral = Handshake.#readKey(message);

    state.mixHash(remoteEphemeral);
    state.mixKey(this.#ephemeralKey.getSharedSecret(remoteEphemeral));

    const remainder = message.subarray(KEY_LENGTH);
    const remoteStatic = this.#readStatic(remainder);

    state.mixKey(this.#ephemeralKey.getSharedSecret(remoteStatic));

    const remote = this.#validateIdentityPayload(remainder.subarray(ENCRYPTED_KEY_LENGTH));
    const encryptedStatic = state.encryptAndHash(this.#staticKey.publicKey);

    state.mixKey(this.#staticKey.getSharedSecret(remoteEphemeral));

    const identityPayload = state.encryptAndHash(this.#buildIdentityPayload());
    const [sendCipher, receiveCipher] = state.split();

    return {
      kind: StepKind.Complete,
      message: concatBytes(encryptedStatic, identityPayload),
      outcome: this.#createOutcome(sendCipher, receiveCipher, remote)
    };
  }

  #readInitiatorStatic(message: Uint8Array): Step {
    const remoteStatic = this.#readStatic(message);

    this.#state.mixKey(this.#ephemeralKey.getSharedSecret(remoteStatic));

    const remote = this.#validateIdentityPayload(message.subarray(ENCRYPTED_KEY_LENGTH));
    const [receiveCipher, sendCipher] = this.#state.split();

    return {
      kind: StepKind.Complete,
      message: undefined,
      outcome: this.#createOutcome(sendCipher, receiveCipher, remote)
    };
  }

  #createOutcome(
    sendCipher: CipherState,
    receiveCipher: CipherState,
    remote: Uint8Array | undefined
  ): HandshakeOutcome {
    return { sendCipher, receiveCipher, remoteIdentity: remote, signsBatches: this.#options.signBatches === true };
  }

  #readStatic(message: Uint8Array): Uint8Array {
    if (message.length < ENCRYPTED_KEY_LENGTH) throw new Refusal('a message cut short');

    return Handshake.#requirePlaintext(this.#state.decryptAndHash(message.subarray(0, ENCRYPTED_KEY_LENGTH)));
  }

  #validateIdentityPayload(ciphertext: Uint8Array): Uint8Array | undefined {
    const signatureInput = Handshake.#createSignatureInput(this.#state.hash);
    const identityPayload = Handshake.#requirePlaintext(this.#state.decryptAndHash(ciphertext));
    const flags = identityPayload[0];
    const signsBatches = this.#options.signBatches === true;

    if (flags === undefined || (flags & ~HANDSHAKE_FLAGS) !== 0 || ((flags & SIGNS_BATCHES) !== 0) !== signsBatches) {
      throw new Refusal('an identity payload with other flags');
    }

    let remote: Uint8Array | undefined;

    if ((flags & IDENTITY_FLAG) !== 0) {
      remote = identityPayload.slice(1, 1 + KEY_LENGTH);

      const signature = identityPayload.subarray(1 + KEY_LENGTH);

      if (
        remote.length !== KEY_LENGTH ||
        signature.length !== SIGNATURE_LENGTH ||
        !CryptoProvider.resolve().verify(signature, signatureInput, remote)
      ) {
        throw new Refusal('a forged identity signature');
      }
    }

    const { verify } = this.#options;
    const isAuthentic = verify === undefined || (remote !== undefined && verify(remote));

    if (!isAuthentic || (signsBatches && remote === undefined)) throw new Refusal('an untrusted identity');

    return remote;
  }

  #buildIdentityPayload(): Uint8Array {
    const flags = this.#options.signBatches === true ? SIGNS_BATCHES : 0;
    const { identity } = this.#options;

    if (identity === undefined) return Uint8Array.of(flags);

    const signature = CryptoProvider.resolve().sign(Handshake.#createSignatureInput(this.#state.hash), identity);

    return concatBytes(
      Uint8Array.of(flags | IDENTITY_FLAG),
      CryptoProvider.resolve().deriveIdentityKey(identity),
      signature
    );
  }

  static #createSignatureInput(hash: Uint8Array): Uint8Array {
    return concatBytes(IDENTITY_CONTEXT, hash);
  }

  static #readKey(message: Uint8Array): Uint8Array {
    if (message.length < KEY_LENGTH) throw new Refusal('a message cut short');

    return message.slice(0, KEY_LENGTH);
  }

  static #requirePlaintext<T>(value: T | undefined): T {
    if (value === undefined) throw new Refusal('a forged message');

    return value;
  }
}
