import { describe, expect, it } from 'vitest';

import { Bundle } from '../../src/index.js';
import { Role } from '@typeport/duplex-core';
import { Egress } from '../../src/output/ordered/egress.js';
import { traces } from '../support/batch-traces.js';

describe('batch traces', () => {
  it.each(Object.entries(traces))('should match the %s batch trace', (_, turns) => {
    const egress = new Egress();

    for (const { sends, batches } of turns) {
      for (const { channel, connection, size, bundle } of sends) {
        const route = { from: Role.Client, channel, connection: connection || undefined };
        const group = bundle === undefined ? Bundle.COMMON : Bundle.createWithKey(bundle);

        egress.begin(route, group, 0, Infinity, 0).writeEncodedMessage(channel, undefined, new Uint8Array(size));
        expect(egress.commitFrame()).toBe(true);
      }

      const actual: Uint8Array[] = [];

      egress.flush((batch) => actual.push(batch));
      expect(actual).toHaveLength(batches.length);
      batches.forEach((parts, index) => {
        const bytes = Buffer.concat(
          parts.map((part) => (typeof part === 'number' ? Buffer.alloc(part) : Buffer.from(part, 'hex')))
        );

        expect(bytes.equals(actual[index]!)).toBe(true);
      });
    }

    expect(egress.isEmpty).toBe(true);
  });
});
