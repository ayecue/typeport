export class JsonPath {
  static readonly DOCUMENT = new JsonPath(undefined, undefined);

  constructor(
    readonly parent: JsonPath | undefined,
    readonly segment: string | number | undefined
  ) {}

  static fromSegments(segments: readonly (string | number)[]): JsonPath {
    let path = JsonPath.DOCUMENT;

    for (let index = 0; index < segments.length; index++) path = new JsonPath(path, segments[index]);

    return path;
  }

  describe(): string {
    return this.getSegments()
      .map((segment, index) => {
        if (typeof segment === 'number') return `[${segment}]`;
        if (!JsonPath.#isPlainKey(segment)) return `[${JSON.stringify(segment)}]`;

        return index === 0 ? segment : `.${segment}`;
      })
      .join('');
  }

  getSegments(): (string | number)[] {
    const segments: (string | number)[] = [];

    for (let path: JsonPath | undefined = this; path !== undefined; path = path.parent)
      if (path.segment !== undefined) segments.unshift(path.segment);

    return segments;
  }

  static #isPlainKey(key: string): boolean {
    return /^[\p{L}\p{N}_-]+$/u.test(key);
  }
}
