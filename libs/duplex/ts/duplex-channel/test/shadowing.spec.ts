import { describe, expect, it } from 'vitest';

import * as layouts from './layouts.generated.js';
import * as releases from './releases.generated.js';
import * as codec from './shadowing.codec.provider.generated.js';
import * as handshake from './shadowing.handshake.client.generated.js';
import * as units from './units.generated.js';
import { convert, createValues } from './support/shadowing.js';

it('should_convert_the_handshake_payloads_between_the_local_bindings', () => {
  const { length, release } = createValues();
  const client = handshake.Object.handshake;
  const provider = codec.Object.handshake;
  const signals = [layouts.Signal.Kill, layouts.Signal.Hang];

  expect(convert((writer) => client.writeOpen(writer, length), provider.readOpen)).toEqual(length);
  expect(convert((writer) => provider.writeAck(writer, signals), client.readAck)).toEqual(signals);
  expect(convert((writer) => provider.writeRefusal(writer, release.tag), client.readRefusal)).toEqual(release.tag);
});

describe.each([
  ['reader, writer and value', codec],
  ['open, ack and refusal', handshake]
])('a protocol importing schemas as %s', (_aliases, protocol) => {
  it('should_convert_responses_and_stream_items', () => {
    const { length, release } = createValues();
    const shape = new layouts.Shape.Circle({ value: 1.5 });

    expect(
      convert((writer) => protocol.Promise.writeResponseEnd(writer, release), protocol.Promise.readResponseEnd)
    ).toEqual(release);
    expect(
      convert((writer) => protocol.Error.writeMessageItem(writer, length), protocol.Error.readMessageItem)
    ).toEqual(length);
    expect(
      convert((writer) => protocol.Error.writeResponseItem(writer, shape), protocol.Error.readResponseItem)
    ).toEqual(shape);
    expect(protocol.Error.messageItemRange).toEqual([1, Number.POSITIVE_INFINITY]);
  });

  it('should_throw_the_global_range_error_for_an_unknown_member', () => {
    expect(() => convert((writer) => writer.writeU32(9), protocol.RangeError.read)).toThrow(RangeError);
  });
});

it('should_convert_a_message_whose_types_have_the_names_of_globals', () => {
  const { length, release } = createValues();
  const message = new codec.Promise({
    length,
    signals: [layouts.Signal.Interrupt],
    tag: release.tag,
    map: new codec.Map({
      units: new Map([[units.Unit.Inch, length]]),
      data: new codec.Uint8Array({ data: new Uint8Array([1, 2]) })
    }),
    counts: { first: 1 }
  });
  const decoded = convert((writer) => message.write(writer), codec.Promise.read);

  expect(decoded).toEqual(message);
  expect(decoded.map.units).toBeInstanceOf(Map);
});

it('should_export_the_imported_schemas_under_their_aliases', () => {
  expect([codec.reader.Length, codec.writer.Shape, codec.value.Release]).toEqual([
    units.Length,
    layouts.Shape,
    releases.Release
  ]);
  expect([handshake.open.Length, handshake.ack.Shape, handshake.refusal.Release]).toEqual([
    units.Length,
    layouts.Shape,
    releases.Release
  ]);
});
