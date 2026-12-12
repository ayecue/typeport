import type { ValueType } from './metadata.js';
import { Tag } from './tag.js';

export class FieldMetadata {
  constructor(
    readonly name: string,
    readonly property: string,
    readonly type: ValueType,
    readonly tags: readonly Tag[],
    readonly docs?: string
  ) {}

  static findByTag(fields: readonly FieldMetadata[], tag: string): FieldMetadata | undefined {
    return fields.find((field) => Tag.find(field.tags, tag) !== undefined);
  }
}
