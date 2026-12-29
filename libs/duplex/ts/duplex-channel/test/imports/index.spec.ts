import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { describe, expect, it } from 'vitest';

import { HookChange, Installation, InstallationStatus } from '@typeport/duplex-test-support/fixtures/hooks.client';
import { Normalize } from '@typeport/duplex-test-support/fixtures/measure.provider';
import { Channel, Release, ReleaseTag } from '@typeport/duplex-test-support/fixtures/releases';
import { Length, Unit } from '@typeport/duplex-test-support/fixtures/units';

describe('a protocol importing a schema', () => {
  it('should encode imported types at the schema minor selected by the protocol', () => {
    const normalize = new Normalize({ length: new Length({ value: 3, unit: Unit.Inch, precision: 2 }) });
    const writer = new BinaryWriter();

    writer.minor = 0;
    normalize.write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    expect(Normalize.read(reader).length).toEqual(normalize.length);
    expect(writer.minor).toBe(0);
  });

  it('should decode types from aliased schema imports', () => {
    const notification = new InstallationStatus({
      installation: new Installation({
        tag: new ReleaseTag.Exact({ name: 'hook/v2.0.0' }),
        previous: new ReleaseTag.Label({ value: 'hook/v1.0.0' }),
        releases: [new Release({ tag: new ReleaseTag.Latest(), channel: Channel.Nightly })]
      })
    });
    const writer = new BinaryWriter();

    notification.write(writer);

    expect(InstallationStatus.read(new BinaryReader(writer.getBytes()))).toEqual(notification);
    expect(notification.installation.channel).toBe(Channel.Stable);
  });

  it('should decode union variants with imported union fields', () => {
    const change = new HookChange.Install({ tag: new ReleaseTag.Exact({ name: 'hook/v2.0.0' }) });
    const writer = new BinaryWriter();

    change.write(writer);

    expect(HookChange.read(new BinaryReader(writer.getBytes()))).toEqual(change);
  });
});
