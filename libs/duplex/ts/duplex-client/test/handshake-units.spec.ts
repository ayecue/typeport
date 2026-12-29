import { CORE, HandshakeValue } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { HandshakePayload, VersionTable } from '@typeport/duplex-channel/endpoint';

import { AckVerifier } from '../src/handshake/verification.js';
import { BinaryPayloadCodec } from '@typeport/duplex-channel';
import type { AckControl } from '@typeport/duplex-channel/endpoint';
import { describe, expect, it, vi } from 'vitest';

import { HandshakeRequest } from '../src/handshake/request.js';
import { HandshakeRetry } from '../src/handshake/retry.js';
import { Access } from '@typeport/duplex-test-support/fixtures/open.client';

describe('HandshakeRetry', () => {
  it('should never time out when disabled', () => {
    const retry = new HandshakeRetry(undefined);

    expect(retry.isEnabled).toBe(false);
    for (let index = 0; index < 20; index++) expect(retry.recordCheck()).toBe(true);

    retry.reset();
    expect(retry.isEnabled).toBe(false);
    expect(retry.recordCheck()).toBe(true);
  });

  it('should time out on the first check at zero threshold and after reset', () => {
    const retry = new HandshakeRetry(0);

    expect(retry.isEnabled).toBe(true);
    expect(retry.recordCheck()).toBe(false);
    retry.reset();
    expect(retry.recordCheck()).toBe(false);
  });

  it('should pass checks up to threshold then fail until reset without sharing state', () => {
    const retry = new HandshakeRetry(2);
    const other = new HandshakeRetry(2);

    expect(retry.recordCheck()).toBe(true);
    expect(retry.recordCheck()).toBe(true);
    expect(other.recordCheck()).toBe(true);

    expect(retry.recordCheck()).toBe(false);
    expect(retry.recordCheck()).toBe(false);
    expect(other.recordCheck()).toBe(true);

    retry.reset();
    expect(retry.recordCheck()).toBe(true);
    expect(retry.recordCheck()).toBe(true);
    expect(retry.recordCheck()).toBe(false);
  });
});

describe('HandshakeRequest', () => {
  it('should read the little-endian ID from the last four bytes of the random view', () => {
    const storage = Uint8Array.of(0xaa, 0xbb, 0xff, 0xff, 0xff, 0xff, 0xcc, 0xdd);
    const view = storage.subarray(2, 6);
    const flavour = new VersionTable({ major: 1, minor: 0 }, [{ fingerprint: 42 }]);
    const request = new HandshakeRequest(
      flavour,
      new HandshakePayload(undefined, BinaryPayloadCodec.INSTANCE),
      view,
      undefined
    );

    expect(request.id).toBe(0xffff_ffff);
    expect(request.control.id).toBe(0xffff_ffff);
    expect(request.control.kind).toBe(FrameKind.Open);
    expect(request.control.core).toBe(CORE);
    expect(request.control.protocol).toBe(flavour.version);
    expect(request.control.fingerprint).toBe(42);
    expect(request.control.payload.byteLength).toBe(0);

    const littleEndianRequest = new HandshakeRequest(
      flavour,
      new HandshakePayload(undefined, BinaryPayloadCodec.INSTANCE),
      Uint8Array.of(0xaa, 0xbb, 1, 2, 3, 4),
      undefined
    );

    expect(littleEndianRequest.id).toBe(0x04_03_02_01);
  });

  it('should reject random inputs shorter than four bytes', () => {
    const flavour = new VersionTable({ major: 1, minor: 0 }, [{ fingerprint: 1 }]);

    expect(
      () =>
        new HandshakeRequest(
          flavour,
          new HandshakePayload(undefined, BinaryPayloadCodec.INSTANCE),
          Uint8Array.of(1, 2, 3),
          undefined
        )
    ).toThrowError(RangeError);
  });

  it('should fall back to zero fingerprint when table lacks the version minor', () => {
    const flavour = new VersionTable({ major: 2, minor: 3 }, [{ fingerprint: 7 }]);
    const request = new HandshakeRequest(
      flavour,
      new HandshakePayload(undefined, BinaryPayloadCodec.INSTANCE),
      Uint8Array.of(1, 0, 0, 0),
      undefined
    );

    expect(request.control.fingerprint).toBe(0);
    expect(request.control.protocol).toEqual({ major: 2, minor: 3 });
  });

  it('should encode open payload once at construction', () => {
    const flavour = new VersionTable(Access.version, Access.versions);
    const payload = new HandshakePayload(Access.handshake, BinaryPayloadCodec.INSTANCE);
    const encode = vi.spyOn(payload, 'encode');
    const random = Uint8Array.of(9, 9, 9, 9, 0x78, 0x56, 0x34, 0x12);

    const request = new HandshakeRequest(flavour, payload, random, true);

    expect(encode).toHaveBeenCalledOnce();
    expect(encode).toHaveBeenCalledWith(HandshakeValue.Open, true);
    expect(request.id).toBe(0x12_34_56_78);
    expect(request.control.payload).toEqual(Uint8Array.of(1, 1));
  });
});

describe('AckVerifier', () => {
  const flavour = new VersionTable({ major: 1, minor: 2 }, [
    { fingerprint: 100 },
    { fingerprint: 200 },
    { fingerprint: 300 }
  ]);

  function createAck(overrides: Partial<AckControl> = {}): AckControl {
    return {
      kind: FrameKind.Ack,
      id: 1,
      connection: 1,
      core: CORE,
      protocol: { major: 1, minor: 2 },
      fingerprint: 300,
      deprecation: null,
      payload: new Uint8Array(0),
      ...overrides
    };
  }

  it('should accept matching core protocol and fingerprint at or below flavour minor', () => {
    expect(AckVerifier.isCompatible(createAck(), flavour)).toBe(true);
    expect(AckVerifier.isCompatible(createAck({ protocol: { major: 1, minor: 1 }, fingerprint: 200 }), flavour)).toBe(
      true
    );
    expect(AckVerifier.isCompatible(createAck({ protocol: { major: 1, minor: 0 }, fingerprint: 100 }), flavour)).toBe(
      true
    );
  });

  it('should check fingerprint against the acknowledged minor rather than latest minor', () => {
    expect(AckVerifier.isCompatible(createAck({ protocol: { major: 1, minor: 1 }, fingerprint: 300 }), flavour)).toBe(
      false
    );
    expect(AckVerifier.isCompatible(createAck({ fingerprint: 200 }), flavour)).toBe(false);
    expect(AckVerifier.isCompatible(createAck({ fingerprint: 999 }), flavour)).toBe(false);
  });

  it('should reject newer core or protocol versions and other majors', () => {
    expect(AckVerifier.isCompatible(createAck({ core: { major: CORE.major, minor: CORE.minor + 1 } }), flavour)).toBe(
      false
    );
    expect(AckVerifier.isCompatible(createAck({ core: { major: 0, minor: 0 } }), flavour)).toBe(false);
    expect(AckVerifier.isCompatible(createAck({ core: { major: CORE.major + 1, minor: 0 } }), flavour)).toBe(false);
    expect(AckVerifier.isCompatible(createAck({ protocol: { major: 1, minor: 3 }, fingerprint: 300 }), flavour)).toBe(
      false
    );
    expect(AckVerifier.isCompatible(createAck({ protocol: { major: 0, minor: 0 }, fingerprint: 300 }), flavour)).toBe(
      false
    );
    expect(AckVerifier.isCompatible(createAck({ protocol: { major: 2, minor: 0 }, fingerprint: 300 }), flavour)).toBe(
      false
    );
  });

  it('should reject when versions table has no fingerprint for the acknowledged minor', () => {
    const sparseFlavour = new VersionTable({ major: 1, minor: 2 }, [{ fingerprint: 100 }]);

    expect(
      AckVerifier.isCompatible(createAck({ protocol: { major: 1, minor: 1 }, fingerprint: 100 }), sparseFlavour)
    ).toBe(false);
  });
});
