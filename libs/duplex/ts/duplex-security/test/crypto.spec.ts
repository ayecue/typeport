import { afterEach, describe, expect, it, vi } from 'vitest';

import { NodeCrypto } from '../src/crypto/node.js';
import { ad, key, noble, node, nonce, otherKey } from './support/crypto.js';

afterEach(() => vi.unstubAllGlobals());

describe('native and JavaScript crypto', () => {
  it.each([0, 1, 64, 90_000])(
    'should_produce_identical_ciphertext_and_decrypt_%i_bytes_across_implementations',
    (length) => {
      const plaintext = Uint8Array.from({ length }, (_, index) => index);
      const sealed = node.encrypt(key, nonce, ad, plaintext, ad);

      expect(sealed).toEqual(noble.encrypt(key, nonce, ad, plaintext, ad));
      expect(sealed.length).toBe(ad.length + length + 16);
      for (const crypto of [node, noble]) {
        const opened = crypto.decrypt(key, nonce, ad, sealed.subarray(ad.length), ad);

        expect(opened.subarray(ad.length)).toEqual(plaintext);
      }
    }
  );

  it('should_return_transferable_batches', () => {
    const sealed = node.encrypt(key, nonce, ad, new Uint8Array(20), ad);

    expect(Object.getPrototypeOf(sealed)).toBe(Uint8Array.prototype);
    expect(sealed.buffer.byteLength).toBe(sealed.length);
  });

  it('should_reject_modified_truncated_and_differently_bound_ciphertexts', () => {
    const sealed = noble.encrypt(key, nonce, ad, new Uint8Array(20), new Uint8Array(0));
    const changed = sealed.slice();

    changed[4]! ^= 1;
    for (const crypto of [node, noble]) {
      expect(() => crypto.decrypt(key, nonce, ad, changed, ad)).toThrow();
      expect(() => crypto.decrypt(key, nonce, ad, sealed.subarray(1), ad)).toThrow();
      expect(() => crypto.decrypt(key, nonce, ad, sealed.subarray(0, 15), ad)).toThrow();
      expect(() => crypto.decrypt(key, nonce, new Uint8Array(3), sealed, ad)).toThrow();
      expect(() => crypto.decrypt(otherKey, nonce, ad, sealed, ad)).toThrow();
    }
  });

  it('should_agree_on_keys_and_signatures_across_implementations', () => {
    const publicKey = noble.deriveExchangeKey(otherKey);
    const identity = noble.deriveIdentityKey(key);
    const signature = node.sign(ad, key);

    expect(node.deriveExchangeKey(otherKey)).toEqual(publicKey);
    expect(node.agree(key, publicKey)).toEqual(noble.agree(key, publicKey));
    expect(node.deriveIdentityKey(key)).toEqual(identity);
    expect(signature).toEqual(noble.sign(ad, key));
    for (const crypto of [node, noble]) {
      expect(crypto.verify(signature, ad, identity)).toBe(true);
      expect(crypto.verify(signature, nonce, identity)).toBe(false);
      expect(() => crypto.agree(key, new Uint8Array(32))).toThrow();
    }
  });

  it.each([
    ['process', undefined],
    ['process', {}],
    ['process', { getBuiltinModule: () => ({ getCiphers: () => ['aes-256-gcm'] }) }],
    ['process', { getBuiltinModule: () => ({ getCiphers: () => ['chacha20-poly1305'] }) }]
  ])('should_refuse_to_load_without_native_support_%#', (name, value) => {
    vi.stubGlobal(name, value);
    expect(NodeCrypto.load()).toBeUndefined();
  });
});
