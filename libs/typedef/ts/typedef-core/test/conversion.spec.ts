import { describe, expect, it } from 'vitest';

import { createTask, RuleConversion } from '@typeport/typedef-test-support';
import * as newer from '@typeport/typedef-test-support/conversion/newer';
import * as older from '@typeport/typedef-test-support/conversion/older';

describe('rule conversion', () => {
  it('should fill, copy and map fields going up', () => {
    expect(new RuleConversion().upJob(createTask(older.Level.Verbose))).toEqual(
      new newer.Job({ client: 'ada', owner: 'ada', level: newer.Level.Debug, priority: 2, quiet: true })
    );
  });

  it('should fill a constant and map members going down', () => {
    const job = new newer.Job({ client: 'ada', owner: 'root', level: newer.Level.Debug, priority: 9, quiet: false });

    expect(new RuleConversion().downJob(job)).toEqual(
      new older.Task({ client: 'ada', level: older.Level.Verbose, legacy: 0, quiet: false })
    );
  });

  it('should convert a renamed variant', () => {
    expect(new RuleConversion().upEvent(new older.Event.Start({ at: 3 }))).toEqual(new newer.Event.Begin({ at: 3 }));
  });

  it('should fail an unsupported conversion', () => {
    expect(() => new RuleConversion().upSecret(new older.Secret({ key: 'k' }))).toThrow("`Secret` doesn't convert up");
  });
});
