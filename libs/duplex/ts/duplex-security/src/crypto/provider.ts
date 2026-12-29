import { NobleCrypto } from './noble.js';
import { NodeCrypto } from './node.js';

/** The primitives of `Noise_XX_25519_ChaChaPoly_SHA256` and Ed25519 identities. Invalid input throws. */
export interface Crypto {
  /** Returns a copy of `prefix` followed by the ciphertext and its tag. */
  encrypt(key: Uint8Array, nonce: Uint8Array, ad: Uint8Array, plaintext: Uint8Array, prefix: Uint8Array): Uint8Array;
  /** Returns a copy of `prefix` followed by the plaintext. */
  decrypt(key: Uint8Array, nonce: Uint8Array, ad: Uint8Array, ciphertext: Uint8Array, prefix: Uint8Array): Uint8Array;
  deriveExchangeKey(secret: Uint8Array): Uint8Array;
  agree(secret: Uint8Array, publicKey: Uint8Array): Uint8Array;
  deriveIdentityKey(secret: Uint8Array): Uint8Array;
  sign(message: Uint8Array, secret: Uint8Array): Uint8Array;
  verify(signature: Uint8Array, message: Uint8Array, publicKey: Uint8Array): boolean;
}

export class CryptoProvider {
  static #crypto: Crypto | undefined;

  /** Loads Node's native crypto on first use, and falls back to JavaScript where it's unavailable, as in browsers. */
  static resolve(): Crypto {
    CryptoProvider.#crypto ??= NodeCrypto.load() ?? new NobleCrypto();

    return CryptoProvider.#crypto;
  }
}
