/** Indexed by the importer's minor; each entry is the imported schema's minor. */
export class ImportMinorMapping {
  readonly #minors: readonly number[];

  constructor(minors: readonly number[]) {
    this.#minors = minors;
  }

  resolve(minor: number): number {
    if (minor < this.#minors.length) return this.#minors[minor];

    return this.#minors.at(-1) ?? minor;
  }
}
