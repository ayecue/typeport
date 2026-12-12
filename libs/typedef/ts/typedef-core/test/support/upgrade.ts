import { Migration } from '../migration.generated.js';
import * as newer from '../migration.newer.generated.js';
import * as older from '../migration.older.generated.js';

export class Upgrade extends Migration {
  override upSum(value: older.Pair): newer.Sum {
    return new newer.Sum({ terms: [value.a, value.b] });
  }

  override downChannel(value: newer.Channel): older.Channel {
    if (value === newer.Channel.Remote) throw new RangeError('1.x has no remote channel');

    return value as unknown as older.Channel;
  }

  override downSum(value: newer.Sum): older.Pair {
    const [a, b] = value.terms;

    if (a === undefined || b === undefined || value.terms.length !== 2)
      throw new RangeError('1.x adds exactly two terms');

    return new older.Pair({ a, b });
  }
}

export function createWorld(): older.World {
  return new older.World({
    seed: 'test',
    port: 41000,
    limits: new older.Limits({ textPerLine: 80, tagsPerLine: 4 }),
    channels: [older.Channel.Screen, older.Channel.Log],
    aliases: { ls: 'dir' },
    output: new older.Output.File({ path: '/log', append: true }),
    history: [new older.Output.Text({ value: 'hi' }), new older.Output.Nothing()]
  });
}
