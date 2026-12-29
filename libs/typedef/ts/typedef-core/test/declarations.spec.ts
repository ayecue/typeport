import { ValueKind } from '../src/tags/metadata.js';
import { describe, expect, it } from 'vitest';

import {
  GameProgram,
  Level,
  LineLimits,
  LineLimitsOverlay,
  Program,
  ScheduledProgram,
  Settings,
  SettingsOverlay,
  Signal,
  Tool
} from '@typeport/typedef-test-support/declarations';

describe('generated declarations', () => {
  it('should describe types and fields with their doc comments and value types', () => {
    const nameField = Settings.fields.find((field) => field.property === 'name');
    const settingsType = Tool.fields.find((field) => field.property === 'settings')?.type;
    const levelsType = Settings.fields.find((field) => field.property === 'levels')?.type;

    expect([Settings.docs, Level.docs, nameField?.docs, nameField?.type]).toEqual([
      'Options a tool reads at startup.',
      'Message severity.',
      'Name shown to users.',
      { kind: ValueKind.String }
    ]);
    expect(settingsType?.kind === ValueKind.Struct && settingsType.resolve()).toBe(Settings);
    expect(
      levelsType?.kind === ValueKind.Record && levelsType.key.kind === ValueKind.Enumeration && levelsType.key.resolve()
    ).toBe(Level);
  });

  it('should give a struct tag value as an object of its fields', () => {
    expect(LineLimits.fields[0]?.tags).toEqual([{ name: 'scale', value: { units: 256, per: 360 } }]);
  });

  it('should default lists and records to their literals', () => {
    const settings = new Settings({});

    expect(settings.extensions).toEqual(['src', 'gs']);
    expect(settings.levels).toEqual(new Map([[Level.Error, Signal.Kill]]));
    expect(settings.variables).toEqual({});
    expect(settings.lineLimits).toBeNull();
  });

  it('should keep given lists and records', () => {
    const settings = new Settings({ extensions: [], levels: new Map() });

    expect([settings.extensions, settings.levels.size]).toEqual([[], 0]);
  });

  it('should apply the defaults of the struct it extends and its own', () => {
    const program = new GameProgram({ name: 'backup' });

    expect([program.name, program.params, program.user]).toEqual(['backup', [], 'root']);
    expect(program).toBeInstanceOf(Program);
  });

  it('should list the fields it extends first', () => {
    const program = new ScheduledProgram({ name: 'backup', delay: 5, user: 'guest' });

    expect(ScheduledProgram.fields.map((field) => field.name)).toEqual(['name', 'params', 'user', 'delay']);
    expect([program.user, program.delay]).toEqual(['guest', 5]);
  });

  it('should apply only the changes of an overlay', () => {
    const overlay = new SettingsOverlay({
      greeting: 'hi',
      levels: new Map([[Level.Warning, Signal.Hang]]),
      variables: { a: 'b' },
      lineLimits: new LineLimitsOverlay({ tagsPerLine: 4 })
    });

    const settings = overlay.apply(new Settings({ variables: { c: 'd' } }));

    expect([settings.name, settings.greeting]).toEqual(['tool', 'hi']);
    expect(settings.levels).toEqual(
      new Map([
        [Level.Error, Signal.Kill],
        [Level.Warning, Signal.Hang]
      ])
    );
    expect(settings.variables).toEqual({ c: 'd', a: 'b' });
    expect([settings.lineLimits?.textPerLine, settings.lineLimits?.tagsPerLine]).toEqual([256, 4]);
  });

  it('should clear a nullable struct an overlay sets to null', () => {
    const original = new SettingsOverlay({ lineLimits: new LineLimitsOverlay({}) }).apply(new Settings({}));

    const settings = new SettingsOverlay({ lineLimits: null }).apply(original);

    expect([original.lineLimits === null, settings.lineLimits]).toEqual([false, null]);
  });
});
