import { chacha20poly1305 } from '@noble/ciphers/chacha.js';
import { ed25519, x25519 } from '@noble/curves/ed25519.js';
import { concatBytes } from '@noble/hashes/utils.js';

import type { Crypto } from './provider.js';

export class NobleCrypto implements Crypto {
  encrypt(key: Uint8Array, nonce: Uint8Array, ad: Uint8Array, plaintext: Uint8Array, prefix: Uint8Array): Uint8Array {
    return concatBytes(prefix, chacha20poly1305(key, nonce, ad).encrypt(plaintext));
  }

  decrypt(key: Uint8Array, nonce: Uint8Array, ad: Uint8Array, ciphertext: Uint8Array, prefix: Uint8Array): Uint8Array {
    return concatBytes(prefix, chacha20poly1305(key, nonce, ad).decrypt(ciphertext));
  }

  deriveExchangeKey(secret: Uint8Array): Uint8Array {
    return x25519.getPublicKey(secret);
  }

  agree(secret: Uint8Array, publicKey: Uint8Array): Uint8Array {
    return x25519.getSharedSecret(secret, publicKey);
  }

  deriveIdentityKey(secret: Uint8Array): Uint8Array {
    return ed25519.getPublicKey(secret);
  }

  sign(message: Uint8Array, secret: Uint8Array): Uint8Array {
    return ed25519.sign(message, secret);
  }

  verify(signature: Uint8Array, message: Uint8Array, publicKey: Uint8Array): boolean {
    return ed25519.verify(signature, message, publicKey);
  }
}
