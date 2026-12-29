import { concatBytes, hexToBytes } from '@noble/hashes/utils.js';

import type { Crypto } from './provider.js';

export const KEY_LENGTH = 32;
export const TAG_LENGTH = 16;

interface AeadOperation {
  setAAD(ad: Uint8Array, options: { plaintextLength: number }): void;
  update(bytes: Uint8Array): Uint8Array;
  final(): Uint8Array;
}

interface Cipher extends AeadOperation {
  getAuthTag(): Uint8Array;
}

interface Decipher extends AeadOperation {
  setAuthTag(tag: Uint8Array): void;
}

interface Key {
  export(options: { format: 'der'; type: 'spki' }): Uint8Array;
}

/** The package has no Node types because it also runs in browsers. */
interface NodeCryptoModule {
  getCiphers(): string[];
  createCipheriv(name: string, key: Uint8Array, nonce: Uint8Array, options: { authTagLength: number }): Cipher;
  createDecipheriv(name: string, key: Uint8Array, nonce: Uint8Array, options: { authTagLength: number }): Decipher;
  createPrivateKey(options: { key: Uint8Array; format: 'der'; type: 'pkcs8' }): Key;
  createPublicKey(source: Key | { key: Uint8Array; format: 'der'; type: 'spki' }): Key;
  diffieHellman(keys: { privateKey: Key; publicKey: Key }): Uint8Array;
  sign(algorithm: null, message: Uint8Array, key: Key): Uint8Array;
  verify(algorithm: null, message: Uint8Array, key: Key, signature: Uint8Array): boolean;
}

interface NodeProcess {
  getBuiltinModule?(name: string): NodeCryptoModule | undefined;
}

const CIPHER = 'chacha20-poly1305';
const CIPHER_OPTIONS = { authTagLength: TAG_LENGTH };

/** The DER encodings of raw keys: a fixed header per algorithm, then the key (RFC 8410). */
const X25519 = {
  secretHeader: hexToBytes('302e020100300506032b656e04220420'),
  publicHeader: hexToBytes('302a300506032b656e032100')
};
const ED25519 = {
  secretHeader: hexToBytes('302e020100300506032b657004220420'),
  publicHeader: hexToBytes('302a300506032b6570032100')
};

type Algorithm = typeof X25519;

interface CachedKey {
  readonly bytes: Uint8Array;
  readonly key: Key;
}

export class NodeCrypto implements Crypto {
  readonly #module: NodeCryptoModule;
  readonly #ed25519Secrets = new WeakMap<Uint8Array, CachedKey>();
  readonly #ed25519Publics = new WeakMap<Uint8Array, CachedKey>();

  private constructor(module: NodeCryptoModule) {
    this.#module = module;
  }

  /** Returns `undefined` if the runtime lacks a primitive, as Electron and FIPS builds of OpenSSL can. */
  static load(): NodeCrypto | undefined {
    const { process } = globalThis as { process?: NodeProcess };

    try {
      const module = process?.getBuiltinModule?.('node:crypto');

      if (!module?.getCiphers().includes(CIPHER)) return undefined;

      const crypto = new NodeCrypto(module);
      const secret = new Uint8Array(KEY_LENGTH).fill(1);

      crypto.agree(secret, crypto.deriveExchangeKey(secret));

      return crypto.verify(crypto.sign(secret, secret), secret, crypto.deriveIdentityKey(secret)) ? crypto : undefined;
    } catch {
      return undefined;
    }
  }

  encrypt(key: Uint8Array, nonce: Uint8Array, ad: Uint8Array, plaintext: Uint8Array, prefix: Uint8Array): Uint8Array {
    const cipher = this.#module.createCipheriv(CIPHER, key, nonce, CIPHER_OPTIONS);

    cipher.setAAD(ad, { plaintextLength: plaintext.length });

    const ciphertext = cipher.update(plaintext);

    cipher.final();

    return concatBytes(prefix, ciphertext, cipher.getAuthTag());
  }

  decrypt(key: Uint8Array, nonce: Uint8Array, ad: Uint8Array, ciphertext: Uint8Array, prefix: Uint8Array): Uint8Array {
    const length = ciphertext.length - TAG_LENGTH;

    if (length < 0) throw new Error('a ciphertext without its tag');

    const decipher = this.#module.createDecipheriv(CIPHER, key, nonce, CIPHER_OPTIONS);

    decipher.setAAD(ad, { plaintextLength: length });
    decipher.setAuthTag(ciphertext.subarray(length));

    const plaintext = decipher.update(ciphertext.subarray(0, length));

    // Throws unless the tag matches.
    decipher.final();

    return concatBytes(prefix, plaintext);
  }

  deriveExchangeKey(secret: Uint8Array): Uint8Array {
    return this.#derivePublicKey(X25519, secret);
  }

  agree(secret: Uint8Array, publicKey: Uint8Array): Uint8Array {
    return new Uint8Array(
      this.#module.diffieHellman({
        privateKey: this.#importSecret(X25519, secret),
        publicKey: this.#importPublicKey(X25519, publicKey)
      })
    );
  }

  deriveIdentityKey(secret: Uint8Array): Uint8Array {
    return this.#derivePublicKey(ED25519, secret);
  }

  sign(message: Uint8Array, secret: Uint8Array): Uint8Array {
    return new Uint8Array(this.#module.sign(null, message, this.#getEd25519Secret(secret)));
  }

  verify(signature: Uint8Array, message: Uint8Array, publicKey: Uint8Array): boolean {
    return this.#module.verify(null, message, this.#getEd25519Public(publicKey), signature);
  }

  #getEd25519Secret(secret: Uint8Array): Key {
    const cached = this.#ed25519Secrets.get(secret);

    if (cached !== undefined && NodeCrypto.#sameBytes(cached.bytes, secret)) return cached.key;

    const key = this.#importSecret(ED25519, secret);

    // `new Uint8Array(secret)` always allocates an independent copy even when `secret` is a Node.js `Buffer`
    // (whose `.slice()` returns a shared-memory view).
    this.#ed25519Secrets.set(secret, { bytes: new Uint8Array(secret), key });

    return key;
  }

  #getEd25519Public(publicKey: Uint8Array): Key {
    const cached = this.#ed25519Publics.get(publicKey);

    if (cached !== undefined && NodeCrypto.#sameBytes(cached.bytes, publicKey)) return cached.key;

    const key = this.#importPublicKey(ED25519, publicKey);

    this.#ed25519Publics.set(publicKey, { bytes: new Uint8Array(publicKey), key });

    return key;
  }

  static #sameBytes(left: Uint8Array, right: Uint8Array): boolean {
    if (left.length !== right.length) return false;

    for (let index = 0; index < left.length; index++) if (left[index] !== right[index]) return false;

    return true;
  }

  #derivePublicKey(algorithm: Algorithm, secret: Uint8Array): Uint8Array {
    const publicKey = this.#module.createPublicKey(this.#importSecret(algorithm, secret));

    return new Uint8Array(publicKey.export({ format: 'der', type: 'spki' }).subarray(algorithm.publicHeader.length));
  }

  #importSecret({ secretHeader }: Algorithm, secret: Uint8Array): Key {
    return this.#module.createPrivateKey({ key: concatBytes(secretHeader, secret), format: 'der', type: 'pkcs8' });
  }

  #importPublicKey({ publicHeader }: Algorithm, publicKey: Uint8Array): Key {
    return this.#module.createPublicKey({ key: concatBytes(publicHeader, publicKey), format: 'der', type: 'spki' });
  }
}
