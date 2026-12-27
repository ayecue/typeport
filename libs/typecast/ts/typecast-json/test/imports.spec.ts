import { describe, expect, it } from 'vitest';

import { JsonReader, JsonValidationError } from '../src/index.js';
import { Level, Limits } from '@typeport/typecast-test-support/json/limits';
import { Panel } from '@typeport/typecast-test-support/json/panel';
import { Screen, Terminal } from '@typeport/typecast-test-support/json/screen';
import { readValidatedValue, writeText } from '@typeport/typecast-test-support';

describe('schemas that import another', () => {
  it('should use the classes of the imported schema', () => {
    const screen = new Screen({ limits: new Limits({ textPerLine: 80, tagsPerLine: 4 }), level: Level.Info, lines: 3 });
    const text = writeText(screen);

    expect(text).toBe('{"limits":{"textPerLine":80,"tagsPerLine":4},"level":"Info","lines":3}');
    expect(Screen.readJson(JsonReader.parse(text))).toEqual(screen);
    expect(new Screen({}).limits).toBeInstanceOf(Limits);
  });

  it('should write the fields of a flattened imported struct beside its own', () => {
    const terminal = Terminal.readJson(JsonReader.parse('{"name":"t","textPerLine":40}'));

    expect([terminal.name, terminal.textPerLine, terminal.limits.textPerLine]).toEqual(['t', 40, 40]);
    expect(writeText(terminal)).toBe('{"name":"t","textPerLine":40}');
  });

  it('should validate an imported type as its schema declares it, also under an alias', () => {
    expect(() => readValidatedValue(Panel.readJson, '{"limits":{"textPerLine":0}}')).toThrow(JsonValidationError);
    expect(new Panel({}).level).toBe(Level.Info);
  });
});
