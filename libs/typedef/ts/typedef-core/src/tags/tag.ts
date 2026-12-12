export type TagValue = boolean | number | bigint | string | { readonly [field: string]: TagValue };

export class Tag {
  constructor(
    readonly name: string,
    readonly value?: TagValue
  ) {}

  static find(tags: readonly Tag[], name: string): Tag | undefined {
    return tags.find((tag) => tag.name === name);
  }

  static findAll(tags: readonly Tag[], name: string): Tag[] {
    return tags.filter((tag) => tag.name === name);
  }
}
