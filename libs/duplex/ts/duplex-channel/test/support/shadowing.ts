import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { Channel, Release, ReleaseTag } from '@typeport/duplex-test-support/fixtures/releases';
import { Length, Unit } from '@typeport/duplex-test-support/fixtures/units';

export function createValues() {
  return {
    length: new Length({ value: 3, unit: Unit.Inch }),
    release: new Release({ tag: new ReleaseTag.Label({ value: 'next' }), channel: Channel.Nightly })
  };
}

export function convert<T>(write: (writer: BinaryWriter) => void, read: (reader: BinaryReader) => T): T {
  const writer = new BinaryWriter();

  writer.validate(true);
  write(writer);

  const reader = new BinaryReader(writer.getBytes());

  reader.validates = true;

  const value = read(reader);

  reader.verifyEnd();

  return value;
}
