/** Indexed by the importer's minor; each entry is the imported schema's minor. */
export class ImportMinorMapping {
  readonly #minors: readonly number[];

  constructor(minors: readonly number[]) {
    this.#minors = minors;
  }

  resolve(minor: number): number {
    return ImportMinorMapping.resolve(this.#minors, minor);
  }

  static resolve(minors: readonly number[], minor: number): number {
    if (minor < minors.length) return minors[minor];

    return minors.at(-1) ?? minor;
  }
}
