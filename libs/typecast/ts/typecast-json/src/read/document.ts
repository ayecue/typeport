import { hasLoneSurrogate } from '../encoding/surrogates.js';
import { JsonDecodeError, JsonLocation } from '../errors.js';
import { JsonKind, type JsonNode } from './node.js';
import { JsonParser } from './parser.js';
import type { JsonPath } from './path.js';

/** Parsed with `JSON.parse`; `JsonParser` runs only on an error, to find the syntax error or the value's position. */
export class JsonDocument {
  readonly text: string | undefined;
  readonly value: unknown;
  readonly syntaxError: JsonDecodeError | undefined;
  readonly mayHaveLoneSurrogate: boolean;
  #nodes: JsonNode | undefined;

  private constructor(
    text: string | undefined,
    value: unknown,
    syntaxError: JsonDecodeError | undefined,
    mayHaveLoneSurrogate: boolean
  ) {
    this.text = text;
    this.value = value;
    this.syntaxError = syntaxError;
    this.mayHaveLoneSurrogate = mayHaveLoneSurrogate;
  }

  static parse(text: string, fromValidUtf8 = false): JsonDocument {
    try {
      const mayHaveLoneSurrogate = text.includes('\\u') || (!fromValidUtf8 && hasLoneSurrogate(text));

      return new JsonDocument(text, JSON.parse(text), undefined, mayHaveLoneSurrogate);
    } catch {
      const document = new JsonDocument(text, undefined, undefined, true);

      return new JsonDocument(
        text,
        undefined,
        document.#findSyntaxError() ?? new JsonDecodeError('expected a value', JsonLocation.DOCUMENT_START),
        true
      );
    }
  }

  static createFromError(error: JsonDecodeError): JsonDocument {
    return new JsonDocument('', undefined, error, false);
  }

  static createFromValue(value: unknown): JsonDocument {
    return new JsonDocument(undefined, value, undefined, true);
  }

  /** `JSON.parse` accepts unpaired surrogates. */
  createStringError(path: JsonPath): JsonDecodeError {
    if (this.text === undefined) return new JsonDecodeError('an unpaired surrogate', this.locate(path, false));

    return this.#findSyntaxError() ?? new JsonDecodeError('an unpaired surrogate', JsonLocation.DOCUMENT_START);
  }

  locate(path: JsonPath, key: boolean): JsonLocation {
    if (this.text === undefined) return new JsonLocation(path.describe());

    let node = this.#getNodes();
    const segments = path.getSegments();

    for (const [index, segment] of segments.entries()) {
      if (typeof segment === 'number') {
        if (node.kind !== JsonKind.Array) break;

        node = node.items[segment] ?? node;

        continue;
      }

      if (node.kind !== JsonKind.Object) break;

      const entry = [...node.entries].reverse().find((candidate) => candidate.key.value === segment);

      if (entry === undefined) break;

      node = key && index === segments.length - 1 ? entry.key : entry.value;
    }

    return new JsonLocation(path.describe(), node.line, node.column);
  }

  #getNodes(): JsonNode {
    this.#nodes ??= JsonParser.parse(this.text ?? '');

    return this.#nodes;
  }

  #findSyntaxError(): JsonDecodeError | undefined {
    try {
      this.#nodes = JsonParser.parse(this.text ?? '');

      return undefined;
    } catch (error) {
      if (error instanceof JsonDecodeError) return error;

      throw error;
    }
  }
}
