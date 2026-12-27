import type { FieldMetadata } from './field-metadata.js';
import type { MemberMetadata } from './member-metadata.js';
import type { Tag } from './tag.js';

export enum ValueKind {
  Bool,
  Char,
  String,
  Bytes,
  Number,
  Struct,
  Union,
  Enumeration,
  List,
  Record,
  Nullable
}

export type ValueType =
  | { readonly kind: ValueKind.Bool | ValueKind.Char | ValueKind.String | ValueKind.Bytes | ValueKind.Number }
  | { readonly kind: ValueKind.Struct; readonly resolve: () => StructMetadata }
  | { readonly kind: ValueKind.Union; readonly resolve: () => TypeMetadata }
  | { readonly kind: ValueKind.Enumeration; readonly resolve: () => EnumerationMetadata }
  | { readonly kind: ValueKind.List; readonly item: ValueType }
  | { readonly kind: ValueKind.Record; readonly key: ValueType; readonly value: ValueType }
  | { readonly kind: ValueKind.Nullable; readonly value: ValueType };

export interface TypeMetadata {
  readonly docs?: string;
  readonly tags: readonly Tag[];
}

export interface StructMetadata extends TypeMetadata {
  readonly fields: readonly FieldMetadata[];
}

export interface EnumerationMetadata extends TypeMetadata {
  readonly members: readonly MemberMetadata[];
}
