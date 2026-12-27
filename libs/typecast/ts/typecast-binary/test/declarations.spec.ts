import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '../src/index.js';
import {
  Level,
  LineLimits,
  Output,
  ScheduledProgram,
  Settings,
  Signal
} from '@typeport/typecast-test-support/binary/declarations';
import { decode, encode } from '@typeport/typecast-test-support';

describe('generated binary codec', () => {
  it('should read a struct back as it was written', () => {
    const settings = new Settings({
      level: Level.Warning,
      signal: Signal.Hang,
      levels: new Map([
        [Level.Info, Signal.Hang],
        [Level.Error, Signal.Kill]
      ]),
      aliases: { ls: ['dir'] },
      lineLimits: new LineLimits({ textPerLine: 80, tagsPerLine: 12 }),
      ratio: -0.25
    });

    const decodedSettings = decode((reader) => Settings.read(reader), encode(settings));

    expect(decodedSettings).toEqual(settings);
    expect(encode(decodedSettings)).toEqual(encode(settings));
  });

  it('should write the fields a struct extends before its own', () => {
    const program = new ScheduledProgram({ name: 'backup', params: ['-q'], user: 'guest', delay: 300 });

    const data = encode(program);

    expect(Array.from(data)).toEqual([
      6,
      ...new TextEncoder().encode('backup'),
      1,
      2,
      ...new TextEncoder().encode('-q'),
      5,
      ...new TextEncoder().encode('guest'),
      0xac,
      0x02
    ]);
    expect(decode((reader) => ScheduledProgram.read(reader), data)).toEqual(program);
  });

  it('should read each variant of a union back', () => {
    const outputs = [
      new Output.Text({ value: 'done' }),
      new Output.File({ path: '/var/log', append: true }),
      new Output.Nothing()
    ];

    const decodedOutputs = outputs.map((output) => decode((reader) => Output.read(reader), encode(output)));

    expect(decodedOutputs).toEqual(outputs);
    expect(decodedOutputs.map((output) => output.constructor)).toEqual([Output.Text, Output.File, Output.Nothing]);
  });
});
