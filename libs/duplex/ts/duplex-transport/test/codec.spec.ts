import { BinaryReader } from '@typeport/typecast-binary';
import { describe, expect, it } from 'vitest';

import * as codecs from '../src/codec/definition.generated.js';
import * as wire from '@typeport/duplex-core/wire';
import { FrameReader } from '../src/frame/reader.js';
import { assertRoundTrip, decodeHex } from './support/codec.js';

describe('transport codecs', () => {
  it('should keep binary operations off the wire values', () => {
    for (const value of Object.values(wire)) {
      expect(value).not.toHaveProperty('read');
      expect(value).not.toHaveProperty('write');
      if (typeof value !== 'function') continue;
      expect(value.prototype).not.toHaveProperty('write');
    }
  });

  it('should preserve the header and control bytes', () => {
    const core = new wire.Version({ major: 1, minor: 128 });
    const protocol = new wire.Version({ major: 258, minor: 65535 });
    const id = 0x12345678;
    const fingerprint = 0x89abcdef;
    const open = { id, core, protocol, fingerprint };
    const ack = { ...open, connection: 0x10203040 };

    assertRoundTrip(codecs.BatchHeaderCodec, new wire.BatchHeader({ core: 1, slices: 128 }), '018001');
    assertRoundTrip(
      codecs.RouteCodec,
      new wire.Route({ from: wire.Role.Provider, channel: id, connection: fingerprint }),
      '0178563412efcdab89'
    );
    assertRoundTrip(codecs.FrameKindCodec, wire.FrameKind.Fragment, '11');
    assertRoundTrip(codecs.OpenCodec, new wire.Open(open), '785634120180018202ffff03efcdab89');
    assertRoundTrip(
      codecs.AckCodec,
      new wire.Ack({ ...ack, deprecation: null }),
      '0078563412403020100180018202ffff03efcdab89'
    );
    assertRoundTrip(
      codecs.AckCodec,
      new wire.Ack({ ...ack, deprecation: 'é' }),
      '0178563412403020100180018202ffff03efcdab8902c3a9'
    );
    assertRoundTrip(codecs.CloseCodec, new wire.Close({ reason: wire.ErrorCode.Overload }), '0f');
  });

  it('should preserve an unknown refusal code until frame decoding', () => {
    const hex = '7856341280080180018202ffff0303018001ffff03';
    const refusal = new wire.Refuse({
      id: 0x12345678,
      reason: 1024,
      core: new wire.Version({ major: 1, minor: 128 }),
      protocol: new wire.Version({ major: 258, minor: 65535 }),
      majors: [1, 128, 65535]
    });

    const bytes = decodeHex(`87${hex}`);

    assertRoundTrip(codecs.RefuseCodec, refusal, hex);
    expect(new FrameReader(bytes, 0, bytes.length).readNext()).toMatchObject({
      kind: wire.FrameKind.Refuse,
      reason: wire.ErrorCode.VersionMismatch
    });
    expect(() => codecs.CloseCodec.read(new BinaryReader(decodeHex('8008')))).toThrow(RangeError);
    expect(() => codecs.RoleCodec.read(new BinaryReader(decodeHex('02')))).toThrow(RangeError);
  });

  it('should decode the relay connection within the ack frame', () => {
    const ack = '0078563412403020100180018202ffff03efcdab89';
    const bytes = decodeHex(`0614${ack.slice(0, -2)}86${ack}`);
    const reader = new FrameReader(bytes, 0, bytes.length);

    expect(reader.tryReadAckConnection(reader.readNextRaw()!)).toBeUndefined();
    expect(reader.tryReadAckConnection(reader.readNextRaw()!)).toBe(0x10203040);
  });

  it('should bound a violation to its frame', () => {
    const hex = '0400018001ffffffff0f06';
    const violation = new wire.Violation({ path: [0, 1, 128, 0xffffffff], requirement: wire.Requirement.Limit });

    const bytes = decodeHex(hex);
    const reader = new BinaryReader(bytes, 0, bytes.length - 1);

    assertRoundTrip(codecs.ViolationCodec, violation, hex);
    expect(() => codecs.ViolationCodec.read(reader)).toThrow(RangeError);
    expect(() => codecs.ViolationCodec.read(new BinaryReader(decodeHex('0000')))).toThrow(RangeError);
  });
});
