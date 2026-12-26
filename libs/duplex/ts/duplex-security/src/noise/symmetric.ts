import { hmac } from '@noble/hashes/hmac.js';
import { sha256 } from '@noble/hashes/sha2.js';
import { concatBytes } from '@noble/hashes/utils.js';

import { CipherState } from './cipher.js';

const PROTOCOL_NAME = new TextEncoder().encode('Noise_XX_25519_ChaChaPoly_SHA256');
const NO_BYTES = new Uint8Array(0);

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
