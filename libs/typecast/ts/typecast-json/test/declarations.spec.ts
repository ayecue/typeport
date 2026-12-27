import { describe, expect, it } from 'vitest';

import { JsonDecodeError, JsonLocation, JsonReader, JsonValidationError } from '../src/index.js';
import {
  Account,
  Change,
  Dialect,
  Feature,
  GameProgram,
  LineLimits,
  Output,
  Profile,
  ScheduledProgram,
  Settings,
  SettingsOverlay,
  Tool
} from '@typeport/typecast-test-support/json/declarations';
import { createSettings, readValidatedValue, writeText } from '@typeport/typecast-test-support';

describe('declarations', () => {
  it('should read a struct back as it was written', () => {
    for (const value of [new Settings({}), createSettings()])
      expect(Settings.readJson(JsonReader.parse(writeText(value)))).toEqual(value);
  });

  it('should read a field by its previous name and write it by its name', () => {
    const account = Account.readJson(JsonReader.parse('{"userName":"root"}'));

    expect(account.login).toBe('root');
    expect(writeText(account)).toBe('{"login":"root"}');
  });

  it('should write fields in camel case and nullable values as null', () => {
    expect(writeText(new LineLimits({}))).toBe('{"textPerLine":256,"tagsPerLine":null}');
  });

  it('should write the text the Rust codec writes', () => {
    expect(writeText(createSettings())).toBe(
      '{"name":"tool","maxChars":160000,"greeting":"hello","level":"Warning","signal":"Hang",' +
        '"extensions":["src","gs"],"levels":{"Info":"Hang","Error":"Kill"},"features":{"number-literals":false},' +
        '"variables":{},' +
        '"aliases":{"ls":["dir"]},"lineLimits":{"textPerLine":80,"tagsPerLine":12},"ratio":-0.25}'
    );
  });

  it('should write and read the members of an enumeration tagged lower_case in lowercase', () => {
    const tool = new Tool({ dialect: Dialect.MiniScript });

    expect(writeText(tool).endsWith('"dialect":"miniscript"}')).toBe(true);
    expect(Tool.readJson(JsonReader.parse('{"dialect":"miniscript"}')).dialect).toBe(Dialect.MiniScript);
  });

  it('should read the defaults of absent fields', () => {
    expect(Settings.readJson(JsonReader.parse('{}'))).toEqual(new Settings({}));
  });

  it('should write and read a field by its JSON name', () => {
    const tool = new Tool({ schema: './tool.json' });

    expect(writeText(tool)).toMatch(/^\{"\$schema":"\.\/tool\.json",/);
    expect(Tool.readJson(JsonReader.parse('{"$schema":"./tool.json"}'))).toEqual(tool);
  });

  it('should read an integer written with a fraction or an exponent as JSON.parse does', () => {
    expect(LineLimits.readJson(JsonReader.parse('{"textPerLine":1.0,"tagsPerLine":1e2}'))).toEqual(
      new LineLimits({ textPerLine: 1, tagsPerLine: 100 })
    );
  });

  it('should read fields in any order and skip unknown ones', () => {
    expect(
      LineLimits.readJson(JsonReader.parse('{ "unknown": [1, {"a": null}], "tagsPerLine": 4, "textPerLine": 9 }'))
    ).toEqual(new LineLimits({ textPerLine: 9, tagsPerLine: 4 }));
  });

  it('should write the fields of extended structs into one object', () => {
    const program = new ScheduledProgram({ name: 'backup', params: ['-q'], user: 'guest', delay: 30 });
    const text = writeText(program);

    expect(text).toBe('{"name":"backup","params":["-q"],"user":"guest","delay":30}');
    expect(ScheduledProgram.readJson(JsonReader.parse(text))).toEqual(program);
  });

  it('should reject unknown fields of structs and variants when the reader rejects them', () => {
    const options = { rejectsUnknownFields: true };

    expect(() => ScheduledProgram.readJson(JsonReader.parse('{"name":"a","delay":1,"usr":"b"}', options))).toThrow(
      "`usr` at line 1, column 23: `usr` isn't a field of `ScheduledProgram`"
    );
    expect(() => Output.readJson(JsonReader.parse('{"File":{"path":"/a","apend":true}}', options))).toThrow(
      "`File.apend` at line 1, column 22: `apend` isn't a field of `Output.File`"
    );
    expect(() => Output.readJson(JsonReader.parse('{"Nothing":{"x":1}}', options))).toThrow(
      "`Nothing.x` at line 1, column 13: `x` isn't a field of `Output.Nothing`"
    );
  });

  it('should skip unknown fields by default', () => {
    expect(ScheduledProgram.readJson(JsonReader.parse('{"name":"a","delay":1,"usr":"b"}')).delay).toBe(1);
  });

  it('should write kebab case members, variants and record keys', () => {
    const changes: [Change, string][] = [
      [new Change.SetName({ value: 'a' }), '{"set-name":"a"}'],
      [new Change.ResetAll(), '{"reset-all":{}}']
    ];

    expect(writeText(new Settings({}))).toContain('"features":{"number-literals":false}');
    expect(Settings.readJson(JsonReader.parse('{"features":{"map-shorthand":true}}')).features).toEqual(
      new Map([[Feature.MapShorthand, true]])
    );
    expect(() => Settings.readJson(JsonReader.parse('{"features":{"MapShorthand":true}}'))).toThrow(JsonDecodeError);
    expect(Settings.readJson(JsonReader.parse('{"features":{"Strict":true}}')).features).toEqual(
      new Map([[Feature.StrictMode, true]])
    );
    for (const [change, text] of changes) {
      expect(writeText(change)).toBe(text);
      expect(Change.readJson(JsonReader.parse(text))).toEqual(change);
    }
  });

  it('should write a union as an object with its variant', () => {
    const outputs: [Output, string][] = [
      [new Output.Text({ value: 'hi' }), '{"Text":"hi"}'],
      [new Output.File({ path: '/log', append: true }), '{"File":{"path":"/log","append":true}}'],
      [new Output.Nothing(), '{"Nothing":{}}']
    ];

    for (const [output, text] of outputs) {
      expect(writeText(output)).toBe(text);
      expect(Output.readJson(JsonReader.parse(text))).toEqual(output);
    }
  });

  it('should read overlays with absent and null fields', () => {
    expect(
      Profile.readJson(JsonReader.parse('{"settings":{"maxChars":100,"lineLimits":null},"program":null}'))
    ).toEqual(new Profile({ settings: new SettingsOverlay({ maxChars: 100, lineLimits: null }), program: null }));
  });

  it('should report a missing required field at its object', () => {
    expect(() => GameProgram.readJson(JsonReader.parse('{\n  "user": "root"\n}'))).toThrow(
      new JsonDecodeError('the field `name` is missing', new JsonLocation('', 1, 1))
    );
  });

  it('should report the path, line and column of a value of another type', () => {
    expect(() =>
      Settings.readJson(JsonReader.parse('{\n  "lineLimits": {\n    "textPerLine": "many"\n  }\n}'))
    ).toThrow('`lineLimits.textPerLine` at line 3, column 20: expected a number, not a string');
  });

  it('should report where a value violates its requirement', () => {
    const read = (text: string) => () => readValidatedValue(Settings.readJson, text);

    expect(read('{"aliases":{"ls":[],"":["x"]}}')).toThrow(JsonValidationError);
    expect(read('{"aliases":{"ls":[],"":["x"]}}')).toThrow(
      '`aliases[""]` at line 1, column 21: fewer bytes, items or entries than the 1 required'
    );
    expect(read('{"maxChars": 0}')).toThrow('`maxChars` at line 1, column 14: below the minimum of 1');
  });

  it('should reject an unknown variant or member', () => {
    expect(() => Output.readJson(JsonReader.parse('{"Pipe":{}}'))).toThrow(
      "`Pipe` at line 1, column 9: `Pipe` isn't a variant of `Output`"
    );
    expect(() => Output.readJson(JsonReader.parse('{"Text":"a","Nothing":{}}'))).toThrow(
      'line 1, column 1: a union value is an object with exactly one entry, named after its variant'
    );
    expect(() => Settings.readJson(JsonReader.parse('{"level":"Loud"}'))).toThrow(
      "`level` at line 1, column 10: `Loud` isn't a member of `Level`; the members are `Info`, `Warning`, `Error`"
    );
  });
});

describe('declarations read from values', () => {
  it('should read a value as its JSON text would read', () => {
    const value = { lineLimits: { textPerLine: 9, tagsPerLine: 4 } };

    expect(Settings.readJson(JsonReader.createFromValue(value))).toEqual(
      Settings.readJson(JsonReader.parse(JSON.stringify(value)))
    );
  });

  it('should read an entry whose value is undefined as absent', () => {
    expect(LineLimits.readJson(JsonReader.createFromValue({ textPerLine: 1, tagsPerLine: undefined }))).toEqual(
      new LineLimits({ textPerLine: 1 })
    );
  });

  it('should report the path of a value of another type without a line and column', () => {
    expect(() => Settings.readJson(JsonReader.createFromValue({ lineLimits: { textPerLine: 'many' } }))).toThrow(
      new JsonDecodeError('expected a number, not a string', new JsonLocation('lineLimits.textPerLine'))
    );
    expect(() => GameProgram.readJson(JsonReader.createFromValue({ user: 'root' }))).toThrow(
      'the value: the field `name` is missing'
    );
  });

  it('should refuse values JSON has no form for', () => {
    expect(() => Settings.readJson(JsonReader.createFromValue({ lineLimits: new Map() }))).toThrow(
      '`lineLimits`: expected an object, not a Map'
    );
    expect(() => LineLimits.readJson(JsonReader.createFromValue({ textPerLine: Number.NaN }))).toThrow('`textPerLine`');
    expect(() => Account.readJson(JsonReader.createFromValue({ userName: '\ud83d' }))).toThrow(
      '`userName`: an unpaired surrogate'
    );
  });
});
