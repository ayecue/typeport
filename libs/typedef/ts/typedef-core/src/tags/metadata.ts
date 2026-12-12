import type { FieldMetadata } from './field-metadata.js';
import type { MemberMetadata } from './member-metadata.js';
import type { Tag } from './tag.js';

export type ValueType =
  | { readonly kind: 'bool' | 'char' | 'string' | 'bytes' | 'number' }
  | { readonly kind: 'struct'; readonly resolve: () => StructMetadata }
  | { readonly kind: 'union'; readonly resolve: () => TypeMetadata }
  | { readonly kind: 'enumeration'; readonly resolve: () => EnumerationMetadata }
  | { readonly kind: 'list'; readonly item: ValueType }
  | { readonly kind: 'record'; readonly key: ValueType; readonly value: ValueType }
  | { readonly kind: 'nullable'; readonly value: ValueType };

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
