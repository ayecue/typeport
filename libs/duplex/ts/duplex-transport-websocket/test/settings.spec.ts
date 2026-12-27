import { describe, expect, it } from 'vitest';

import { TransportSettings } from '../src/index.js';

describe('TransportSettings', () => {
  it('should return fresh frozen transport options with only the four transport keys', () => {
    const settings = TransportSettings.read({});

    expect(Object.isFrozen(settings)).toBe(true);
    expect(Object.keys(settings).sort()).toEqual(['logger', 'metrics', 'scheduler', 'security']);
    expect(settings.security).toBeUndefined();
    expect(settings.metrics).toBeUndefined();
    expect(settings.logger).toBeUndefined();
    expect(settings.scheduler).toBeUndefined();
  });

  it('should copy transport references without aliasing input objects or ignoring undefined keys', () => {
    const security = { sign: true };
    const metrics = { marker: 'metrics' };
    const transport = { security, metrics };
    const settings = TransportSettings.read({ transport, maxPayload: 1024 } as never);

    expect(settings).not.toBe(transport);
    expect(Object.isFrozen(settings)).toBe(true);
    expect(settings.security).toBe(security);
    expect(settings.metrics).toBe(metrics);
    expect(settings.scheduler).toBeUndefined();
    expect(settings.logger).toBeUndefined();

    expect(() => TransportSettings.read({ security: undefined } as never)).not.toThrow();
  });

  it.each(['security', 'scheduler', 'metrics', 'logger'] as const)(
    'should reject misplaced %s at the connection options level',
    (key) => {
      expect(() => TransportSettings.read({ [key]: {} } as never)).toThrowError(
        new TypeError(`Unexpected ${key} in options`)
      );
    }
  );

  it('should reject misplaced connection keys inside transport options', () => {
    for (const key of ['maxPayload', 'maxPendingBytes', 'transport']) {
      expect(() => TransportSettings.read({ transport: { [key]: 1 } } as never)).toThrowError(
        new TypeError(`Unexpected ${key} in options.transport`)
      );
    }
  });

  it('should reject null or non object options and transport values', () => {
    expect(() => TransportSettings.read(null as never)).toThrowError(new TypeError('Expected options to be an object'));
    expect(() => TransportSettings.read('bad' as never)).toThrowError(
      new TypeError('Expected options to be an object')
    );

    for (const transport of [null, 5, 'tcp']) {
      expect(() => TransportSettings.read({ transport } as never)).toThrowError(
        new TypeError('Expected options.transport to be an object')
      );
    }
  });

  it('should reject misplaced keys inherited through prototypes as well', () => {
    const options = Object.create({ security: { sign: true } });

    expect(() => TransportSettings.read(options)).toThrowError(new TypeError('Unexpected security in options'));
  });
});
