import { NobleCrypto } from '../../src/crypto/noble.js';
import { NodeCrypto } from '../../src/crypto/node.js';

export const noble = new NobleCrypto();

export const node = NodeCrypto.load()!;

export const key = Uint8Array.from({ length: 32 }, (_, index) => index);

export const otherKey = new Uint8Array(32).fill(9);

export const nonce = new Uint8Array(12).fill(3);

export const ad = Uint8Array.of(1, 130, 1);
