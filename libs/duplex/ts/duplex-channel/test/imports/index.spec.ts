import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { describe, expect, it } from 'vitest';

import { HookChange, Installation, InstallationStatus } from '../hooks.client.generated.js';
import { Normalize } from '../measure.provider.generated.js';
import { Channel, Release, ReleaseTag } from '../releases.generated.js';
import { Length, Unit } from '../units.generated.js';

describe('a protocol importing a schema', () => {
  it('should_encode_imported_types_at_the_schema_minor_selected_by_the_protocol', () => {
    const normalize = new Normalize({ length: new Length({ value: 3, unit: Unit.Inch, precision: 2 }) });
    const writer = new BinaryWriter();

    writer.minor = 0;
    normalize.write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    expect(Normalize.read(reader).length).toEqual(normalize.length);
    expect(writer.minor).toBe(0);
  });

  it('should_decode_types_from_aliased_schema_imports', () => {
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

  it('should_decode_union_variants_with_imported_union_fields', () => {
    const change = new HookChange.Install({ tag: new ReleaseTag.Exact({ name: 'hook/v2.0.0' }) });
    const writer = new BinaryWriter();

    change.write(writer);

    expect(HookChange.read(new BinaryReader(writer.getBytes()))).toEqual(change);
  });
});
