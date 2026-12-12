import type { MemberMetadata } from '@typeport/typedef-core';

import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';

export interface JsonValueCodec<T> {
  write(writer: JsonWriter, value: T): void;
  read(reader: JsonReader): T;
}

export interface JsonClass<T> {
  readJson(reader: JsonReader): T;
}

export interface JsonEnumerationNamespace {
  readonly members: readonly MemberMetadata[];
  /** The minor that added each member newer than minor 0. */
  readonly jsonAdditions?: ReadonlyMap<number, number>;
  readonly jsonTexts?: ReadonlyMap<number, string>;
}
