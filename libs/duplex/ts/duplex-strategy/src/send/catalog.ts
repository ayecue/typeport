import type { SendSession } from './description.js';

export interface OutgoingType {
  readonly id: number;
  readonly sender: number;
  readonly since: number;
  readonly hasResponse: boolean;
  readonly hasMessageStream: boolean;
  getSnapshotKey?(message: never): number;
}

export class OutgoingCatalog<T extends OutgoingType> {
  readonly #types: readonly T[];
  readonly #sender: number;
  readonly #major: number;
  readonly #minor: number;

  constructor(types: readonly T[], sender: number, major: number, minor: number) {
    this.#types = [...types];
    this.#sender = sender;
    this.#major = major;
    this.#minor = minor;
  }

  declares(type: T): boolean {
    return type.sender === this.#sender && this.#types[type.id] === type && type.since <= this.#minor;
  }

  supportsSnapshot(type: T, session: SendSession): boolean {
    return (
      session.native &&
      session.major === this.#major &&
      this.declares(type) &&
      type.since <= session.minor &&
      !type.hasResponse &&
      !type.hasMessageStream &&
      typeof type.getSnapshotKey === 'function'
    );
  }
}
