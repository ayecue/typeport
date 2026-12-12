import type { Tag } from './tag.js';

export interface MemberMetadata {
  readonly name: string;
  readonly value: number;
  readonly docs?: string;
  readonly tags: readonly Tag[];
}
