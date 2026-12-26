import { CryptoProvider } from '../crypto/provider.js';

export class KeyPair {
  readonly publicKey: Uint8Array;
  readonly #secret: Uint8Array;

  constructor(secret: Uint8Array) {
    this.#secret = secret;
    this.publicKey = CryptoProvider.resolve().deriveExchangeKey(secret);
  }

  getSharedSecret(publicKey: Uint8Array): Uint8Array {
    return CryptoProvider.resolve().agree(this.#secret, publicKey);
  }
}
