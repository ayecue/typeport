import { describe, expect, it } from 'vitest';

import { Handshake } from '../src/handshake/exchange.js';
import { SecurityRole, type SecurityOptions } from '../src/handshake/options.js';
import { Refusal } from '../src/handshake/refusal.js';
import { CipherState } from '../src/noise/cipher.js';
import { KeyPair } from '../src/noise/keys.js';

describe('duplex-security handshake and cipher edges', () => {
  it('should pass through plaintext/ciphertext with optional prefix when CipherState is unkeyed', () => {
    const cipher = new CipherState();
    const ad = Uint8Array.of(1, 2);
    const body = Uint8Array.of(3, 4, 5);
    const prefix = Uint8Array.of(9);

    expect(cipher.encrypt(ad, body)).toEqual(body);
    expect(cipher.encrypt(ad, body, prefix)).toEqual(Uint8Array.of(9, 3, 4, 5));
    expect(cipher.decrypt(ad, body)).toEqual(body);
    expect(cipher.decrypt(ad, body, prefix)).toEqual(Uint8Array.of(9, 3, 4, 5));
  });

  it('should refuse out-of-turn messages and truncated handshake frames', () => {
    const prologue = new TextEncoder().encode('test-prologue');
    const initiatorOptions: SecurityOptions = { role: SecurityRole.Initiator, signBatches: false };
    const responderOptions: SecurityOptions = { role: SecurityRole.Responder, signBatches: false };

    const initiator = new Handshake(
      initiatorOptions,
      prologue,
      new KeyPair(new Uint8Array(32).fill(1)),
      new KeyPair(new Uint8Array(32).fill(2))
    );
    const responder = new Handshake(
      responderOptions,
      prologue,
      new KeyPair(new Uint8Array(32).fill(3)),
      new KeyPair(new Uint8Array(32).fill(4))
    );

    // Initiator receiving before start() is out of turn
    expect(() => initiator.readMessage(new Uint8Array(32))).toThrow(Refusal);

    // Responder receiving truncated first message
    expect(() => responder.readMessage(new Uint8Array(10))).toThrow(Refusal);

    const msg1 = initiator.start();
    const step1 = responder.readMessage(msg1);

    // Responder receiving a second message with wrong turn/tampered payload
    expect(() => responder.readMessage(new Uint8Array(10))).toThrow(Refusal);
    expect(step1).toBeDefined();
  });
});
