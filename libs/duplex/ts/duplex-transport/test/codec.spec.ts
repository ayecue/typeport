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

    assertRoundTrip(codecs.BatchHeaderCodec, new wire.BatchHeader({ core: 1, slices: 128 }), '018002');
    assertRoundTrip(
      codecs.RouteCodec,
      new wire.Route({ from: wire.Role.Provider, channel: id, connection: fingerprint }),
      '0178563412efcdab89'
    );
    assertRoundTrip(codecs.FrameKindCodec, wire.FrameKind.Fragment, '11');
    assertRoundTrip(codecs.OpenCodec, new wire.Open(open), '78563412efcdab890180028204dfff07');
    assertRoundTrip(
      codecs.AckCodec,
      new wire.Ack({ ...ack, deprecation: null }),
      '007856341240302010efcdab890180028204dfff07'
    );
    assertRoundTrip(
      codecs.AckCodec,
      new wire.Ack({ ...ack, deprecation: 'é' }),
      '017856341240302010efcdab890180028204dfff0702c3a9'
    );
    assertRoundTrip(codecs.CloseCodec, new wire.Close({ reason: wire.ErrorCode.Overload }), '0e');
  });

  it('should preserve an unknown refusal code until frame decoding', () => {
    const hex = '7856341280100180028204dfff0703018002dfff07';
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
    expect(() => codecs.CloseCodec.read(new BinaryReader(decodeHex('10')))).toThrow(RangeError);
    expect(() => codecs.RoleCodec.read(new BinaryReader(decodeHex('02')))).toThrow(RangeError);
  });

  it('should decode the relay connection within the ack frame', () => {
    const ack = '007856341240302010efcdab890180028204dfff07';
    const bytes = decodeHex(`0614${ack.slice(0, -2)}86${ack}`);
    const reader = new FrameReader(bytes, 0, bytes.length);

    expect(reader.tryReadAckConnection(reader.readNextRaw()!)).toBeUndefined();
    expect(reader.tryReadAckConnection(reader.readNextRaw()!)).toBe(0x10203040);
  });

  it('should bound a violation to its frame', () => {
    const hex = '050400018002f7ffffff1f';
    const violation = new wire.Violation({ path: [0, 1, 128, 0xffffffff], requirement: wire.Requirement.Limit });

    const bytes = decodeHex(hex);
    const reader = new BinaryReader(bytes, 0, bytes.length - 1);

    assertRoundTrip(codecs.ViolationCodec, violation, hex);
    expect(() => codecs.ViolationCodec.read(reader)).toThrow(RangeError);
    expect(() => codecs.ViolationCodec.read(new BinaryReader(decodeHex('0600')))).toThrow(RangeError);
  });
});
