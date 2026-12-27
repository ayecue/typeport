import { describe, expect, it } from 'vitest';

import { Upgrade, createWorld } from '@typeport/typedef-test-support';
import * as newer from '@typeport/typedef-test-support/migration/newer';
import * as older from '@typeport/typedef-test-support/migration/older';

describe('migration', () => {
  it('should convert renamed types, fields, variants and members up', () => {
    const daemon = new Upgrade().upDaemon(createWorld());

    expect(daemon.daemonPort).toBe(41000);
    expect(daemon.channels).toEqual([newer.Channel.Screen, newer.Channel.Journal]);
    expect(daemon.output).toEqual(new newer.Output.Append({ path: '/log', append: true }));
    expect(daemon.history).toEqual([new newer.Output.Text({ value: 'hi' }), new newer.Output.Nothing()]);
  });

  it('should default the fields the older major lacks', () => {
    expect(new Upgrade().upDaemon(createWorld()).idleTimeout).toBe(600);
  });

  it('should convert back down without the fields the older major lacks', () => {
    const upgrade = new Upgrade();

    expect(upgrade.downDaemon(upgrade.upDaemon(createWorld()))).toEqual(createWorld());
  });

  it('should convert with the methods written by hand', () => {
    const upgrade = new Upgrade();
    const sum = upgrade.upSum(new older.Pair({ a: 2n, b: 3n }));

    expect(sum.terms).toEqual([2n, 3n]);
    expect(upgrade.downSum(sum)).toEqual(new older.Pair({ a: 2n, b: 3n }));
  });

  it('should fail the conversion of a value containing one the other major lacks', () => {
    const upgrade = new Upgrade();
    const daemon = upgrade.upDaemon(createWorld());
    const remote = new newer.Daemon({
      seed: daemon.seed,
      limits: daemon.limits,
      channels: [newer.Channel.Remote],
      aliases: {},
      output: null
    });

    expect(() => upgrade.downDaemon(remote)).toThrow('1.x has no remote channel');
  });
});
