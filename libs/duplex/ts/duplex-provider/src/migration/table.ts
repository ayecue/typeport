import { Role, type Protocol } from '@typeport/duplex-core';
import type { MigrationEntry } from './step.js';
import { MigrationPath } from './path.js';

export class MigrationTable {
  readonly #protocol: Protocol;
  readonly #role: Role;
  readonly #migrations = new Map<number, MigrationEntry>();

  constructor(protocol: Protocol, role: Role, migrations: readonly MigrationEntry[] = []) {
    this.#protocol = protocol;
    this.#role = role;
    if (migrations.length === 0) return;
    if (role !== Role.Provider) throw new TypeError('only a provider can register protocol migrations');
    for (const migration of migrations) this.#insert(migration);
    this.#validateChain();
  }

  findPath(major: number, native: number): MigrationPath | undefined {
    const steps: MigrationEntry[] = [];
    const visited = new Set<number>();
    let current = major;

    while (current < native) {
      if (visited.has(current)) return undefined;
      visited.add(current);

      const migration = this.#migrations.get(current);

      if (migration === undefined) return undefined;
      if (steps.length > 0 && steps[steps.length - 1]!.newer !== migration.older) return undefined;
      steps.push(migration);
      current = migration.newer.version.major;
    }

    if (steps.length === 0 || current !== native || steps[steps.length - 1]!.newer !== this.#protocol) return undefined;

    return new MigrationPath(steps);
  }

  getReachableMajors(native: number): number[] {
    const majors: number[] = [];

    for (const major of [...this.#migrations.keys()].sort((a, b) => a - b))
      if (this.findPath(major, native) !== undefined) majors.push(major);
    majors.push(native);

    return majors;
  }

  #insert(migration: MigrationEntry): void {
    const { older, newer } = migration;
    const target = this.#protocol;

    if (older.channel !== target.channel || older.channelId !== target.channelId)
      throw new TypeError(`migration source "${older.channel}" does not match protocol "${target.channel}"`);
    if (newer.channel !== target.channel || newer.channelId !== target.channelId)
      throw new TypeError(`migration target "${newer.channel}" does not match protocol "${target.channel}"`);
    if (!older.peers.includes(this.#role) || !newer.peers.includes(this.#role))
      throw new TypeError(`migration for "${target.channel}" does not include the provider role`);
    if (older.version.major >= newer.version.major)
      throw new TypeError(
        `migration for "${target.channel}" must target a newer major, got ${older.version.major} to ${newer.version.major}`
      );
    if (newer.version.major > target.version.major)
      throw new TypeError(
        `migration target major ${newer.version.major} exceeds listener major ${target.version.major}`
      );
    if (newer.version.major === target.version.major && newer !== target)
      throw new TypeError(`final migration for "${target.channel}" must target the listener's protocol descriptor`);

    const major = older.version.major;

    if (this.#migrations.has(major)) throw new TypeError(`duplicate migration for "${target.channel}" major ${major}`);

    this.#migrations.set(major, migration);
  }

  #validateChain(): void {
    const native = this.#protocol.version.major;

    for (const start of this.#migrations.values()) {
      this.#validateStart(start, native);
    }
  }

  #validateStart(start: MigrationEntry, native: number): void {
    const visited = new Set<number>();
    let step: MigrationEntry = start;

    while (true) {
      const major = step.older.version.major;

      if (visited.has(major)) throw new TypeError(`cyclic migration for "${this.#protocol.channel}" at major ${major}`);
      visited.add(major);

      const nextMajor = step.newer.version.major;

      if (nextMajor === native) {
        if (step.newer !== this.#protocol)
          throw new TypeError(
            `final migration for "${this.#protocol.channel}" must target the listener's protocol descriptor`
          );

        return;
      }

      const next = this.#migrations.get(nextMajor);

      if (next === undefined)
        throw new TypeError(`missing migration for "${this.#protocol.channel}" major ${nextMajor} to ${native}`);
      if (step.newer !== next.older)
        throw new TypeError(
          `mismatched intermediate protocol descriptor for "${this.#protocol.channel}" major ${nextMajor}`
        );

      step = next;
    }
  }
}
