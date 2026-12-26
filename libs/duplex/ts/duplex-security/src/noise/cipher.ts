import { concatBytes } from '@noble/hashes/utils.js';

import { CryptoProvider } from '../crypto/provider.js';

const NONCE_LENGTH = 12;
const COUNTER_OFFSET = 4;
const NO_BYTES = new Uint8Array(0);

export class CipherState {
  readonly #key: Uint8Array | undefined;
  #counter = 0n;

  constructor(key?: Uint8Array) {
    this.#key = key;
  }

  encrypt(associatedData: Uint8Array, plaintext: Uint8Array, prefix: Uint8Array = NO_BYTES): Uint8Array {
    if (this.#key === undefined) return concatBytes(prefix, plaintext);

    const nonce = CipherState.#createNonce(this.#counter);
    const ciphertext = CryptoProvider.resolve().encrypt(this.#key, nonce, associatedData, plaintext, prefix);

    this.#counter++;

    return ciphertext;
  }

  decrypt(associatedData: Uint8Array, ciphertext: Uint8Array, prefix: Uint8Array = NO_BYTES): Uint8Array | undefined {
    if (this.#key === undefined) return concatBytes(prefix, ciphertext);
    try {
      const nonce = CipherState.#createNonce(this.#counter);
      const plaintext = CryptoProvider.resolve().decrypt(this.#key, nonce, associatedData, ciphertext, prefix);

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
