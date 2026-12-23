import { hmac } from '@noble/hashes/hmac.js';
import { sha256 } from '@noble/hashes/sha2.js';
import { concatBytes } from '@noble/hashes/utils.js';

import { COUNTER_OFFSET, NO_BYTES, NONCE_LENGTH, PROTOCOL_NAME } from '../const.js';
import { resolveCrypto } from './crypto.js';

export class CipherState {
  readonly #key: Uint8Array | undefined;
  #counter = 0n;

  constructor(key?: Uint8Array) {
    this.#key = key;
  }

  encrypt(associatedData: Uint8Array, plaintext: Uint8Array, prefix: Uint8Array = NO_BYTES): Uint8Array {
    if (this.#key === undefined) return concatBytes(prefix, plaintext);

    const nonce = CipherState.#createNonce(this.#counter);
    const ciphertext = resolveCrypto().encrypt(this.#key, nonce, associatedData, plaintext, prefix);

    this.#counter++;

    return ciphertext;
  }

  decrypt(associatedData: Uint8Array, ciphertext: Uint8Array, prefix: Uint8Array = NO_BYTES): Uint8Array | undefined {
    if (this.#key === undefined) return concatBytes(prefix, ciphertext);
    try {
      const nonce = CipherState.#createNonce(this.#counter);
      const plaintext = resolveCrypto().decrypt(this.#key, nonce, associatedData, ciphertext, prefix);

      this.#counter++;

      return plaintext;
    } catch {
      return undefined;
    }
  }

  static #createNonce(counter: bigint): Uint8Array {
    const nonce = new Uint8Array(NONCE_LENGTH);

    new DataView(nonce.buffer).setBigUint64(COUNTER_OFFSET, counter, true);

    return nonce;
  }
}

export class SymmetricState {
  #chainingKey: Uint8Array = PROTOCOL_NAME.slice();
  #hash: Uint8Array = PROTOCOL_NAME.slice();
  #cipher = new CipherState();

  constructor(prologue: Uint8Array) {
    this.mixHash(prologue);
  }

  get hash(): Uint8Array {
    return this.#hash;
  }

  mixHash(data: Uint8Array): void {
    this.#hash = sha256(concatBytes(this.#hash, data));
  }

  mixKey(input: Uint8Array): void {
    const [chainingKey, key] = SymmetricState.#deriveHkdf(this.#chainingKey, input);

    this.#chainingKey = chainingKey;
    this.#cipher = new CipherState(key);
  }

  encryptAndHash(plaintext: Uint8Array): Uint8Array {
    const ciphertext = this.#cipher.encrypt(this.#hash, plaintext);

    this.mixHash(ciphertext);

    return ciphertext;
  }

  decryptAndHash(ciphertext: Uint8Array): Uint8Array | undefined {
    const plaintext = this.#cipher.decrypt(this.#hash, ciphertext);

    if (plaintext !== undefined) this.mixHash(ciphertext);

    return plaintext;
  }

  split(): [CipherState, CipherState] {
    const [initiator, responder] = SymmetricState.#deriveHkdf(this.#chainingKey, NO_BYTES);

    return [new CipherState(initiator), new CipherState(responder)];
  }

  static #deriveHkdf(chainingKey: Uint8Array, input: Uint8Array): [Uint8Array, Uint8Array] {
    const temporary = hmac(sha256, chainingKey, input);
    const first = hmac(sha256, temporary, Uint8Array.of(1));
    const second = hmac(sha256, temporary, concatBytes(first, Uint8Array.of(2)));

    return [first, second];
  }
}

export class KeyPair {
  readonly publicKey: Uint8Array;
  readonly #secret: Uint8Array;

  constructor(secret: Uint8Array) {
    this.#secret = secret;
    this.publicKey = resolveCrypto().deriveExchangeKey(secret);
  }

  getSharedSecret(publicKey: Uint8Array): Uint8Array {
    return resolveCrypto().agree(this.#secret, publicKey);
  }
}
