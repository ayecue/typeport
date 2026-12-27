import { describe, expect, it } from 'vitest';

import { JsonDecodeError } from '../../src/errors.js';
import { JsonKind } from '../../src/read/node.js';
import { JsonParser } from '../../src/read/parser.js';

describe('JsonParser', () => {
  it('should parse all JSON value kinds, escapes and surrogate pairs', () => {
    const node = JsonParser.parse(
      '{"ok":true,"no":false,"nil":null,"num":-1.25e+2,"str":"\\b\\f\\n\\r\\t\\/\\\\\\"\\u0041\\uD83D\\uDE00","arr":[0,1]}'
    );

    expect(node.kind).toBe(JsonKind.Object);
    if (node.kind !== JsonKind.Object) return;
    expect(node.entries).toHaveLength(6);
    expect(node.entries[4]?.value).toMatchObject({ kind: JsonKind.String, value: '\b\f\n\r\t/\\"A😀' });
    expect(node.entries[3]?.value).toMatchObject({ kind: JsonKind.Number, text: '-1.25e+2' });
  });

  it.each([
    { input: '', failure: 'the input ends before a value', line: 1, column: 1 },
    { input: '   \n  ', failure: 'the input ends before a value', line: 2, column: 3 },
    { input: 'true false', failure: 'the document continues after its value', line: 1, column: 6 },
    { input: 'tru', failure: 'expected a value', line: 1, column: 1 },
    { input: 'fals', failure: 'expected a value', line: 1, column: 1 },
    { input: 'nul', failure: 'expected a value', line: 1, column: 1 },
    { input: 'undefined', failure: 'expected a value', line: 1, column: 1 },
    { input: '{1:2}', failure: 'expected a key', line: 1, column: 2 },
    { input: '{"a" 1}', failure: 'expected `:` after a key', line: 1, column: 6 },
    { input: '{"a":1 "b":2}', failure: 'expected `,` or `}`', line: 1, column: 8 },
    { input: '{"a":1,}', failure: 'expected a key', line: 1, column: 8 },
    { input: '[1 2]', failure: 'expected `,` or `]`', line: 1, column: 4 },
    { input: '[1,]', failure: 'expected a value', line: 1, column: 4 },
    { input: '"unterminated', failure: 'an unterminated string', line: 1, column: 14 },
    { input: '"raw\nnewline"', failure: 'a string contains an unescaped control character', line: 1, column: 5 },
    { input: '"\\x"', failure: 'an invalid escape', line: 1, column: 3 },
    { input: '"\\u123"', failure: 'expected four hex digits', line: 1, column: 4 },
    { input: '"\\uD83D"', failure: 'an unpaired surrogate', line: 1, column: 8 },
    { input: '"\\uD83D\\u0041"', failure: 'an unpaired surrogate', line: 1, column: 14 },
    { input: '"\\uDC00"', failure: 'an unpaired surrogate', line: 1, column: 8 },
    { input: '-', failure: 'expected a digit', line: 1, column: 2 },
    { input: '1.', failure: 'expected a digit', line: 1, column: 3 },
    { input: '1e+', failure: 'expected a digit', line: 1, column: 4 },
    { input: '01', failure: 'the document continues after its value', line: 1, column: 2 }
  ])('should report "$failure" for $input', ({ input, failure, line, column }) => {
    expect(() => JsonParser.parse(input)).toThrow(JsonDecodeError);
    try {
      JsonParser.parse(input);
    } catch (error) {
      expect(error).toBeInstanceOf(JsonDecodeError);
      expect((error as JsonDecodeError).failure).toBe(failure);
      expect((error as JsonDecodeError).location.line).toBe(line);
      expect((error as JsonDecodeError).location.column).toBe(column);
    }
  });

  it('should reject nesting beyond 256 levels', () => {
    const deep = '['.repeat(257) + ']'.repeat(257);

    expect(() => JsonParser.parse(deep)).toThrow('value nesting exceeds 256 levels');
  });
});
