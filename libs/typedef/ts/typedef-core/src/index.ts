export { BODY } from './values/body.js';
export { Pattern } from './validation/pattern.js';
export { Requirement } from './validation/requirement.js';
export { ValidationError } from './validation/error.js';
export { FieldMetadata } from './tags/field-metadata.js';
export type { MemberMetadata } from './tags/member-metadata.js';
export {
  ValueKind,
  type EnumerationMetadata,
  type StructMetadata,
  type TypeMetadata,
  type ValueType
} from './tags/metadata.js';
export { Tag, type TagValue } from './tags/tag.js';

/** Code generated for the runtime contract 0.1 imports this constant, so a runtime without it fails to load. */
export const GENERATED_CODE_0_1 = true;
