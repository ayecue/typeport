import { Role, type Protocol } from '@typeport/duplex-core';
import type { Migration } from './step.js';
import { MigrationPath } from './path.js';

export class MigrationTable {
  readonly #protocol: Protocol;
  readonly #role: Role;
  readonly #migrations = new Map<number, Migration>();

  constructor(protocol: Protocol, role: Role, migrations: readonly Migration[] = []) {
    this.#protocol = protocol;
    this.#role = role;
    if (migrations.length === 0) return;
    if (role !== Role.Provider) throw new TypeError('only a provider can register protocol migrations');
    for (const migration of migrations) this.#insert(migration);
    this.#validateChain();
  }

  findPath(major: number, native: number): MigrationPath | undefined {
    const steps: Migration[] = [];

    for (let from = major; from < native; from++) {
      const migration = this.#migrations.get(from);

      if (migration === undefined) return undefined;
      if (steps.length > 0 && steps[steps.length - 1]!.newer !== migration.older) return undefined;
      steps.push(migration);
    }

    if (steps.length === 0 || steps[steps.length - 1]!.newer !== this.#protocol) return undefined;

    return new MigrationPath(steps);
  }

  getReachableMajors(native: number): number[] {
    const majors: number[] = [];

    for (let major = 0; major < native; major++) if (this.findPath(major, native) !== undefined) majors.push(major);
    majors.push(native);

    return majors;
  }

  #insert(migration: Migration): void {
    const { older, newer } = migration;
    const target = this.#protocol;

    if (older.channel !== target.channel || older.channelId !== target.channelId)
      throw new TypeError(`migration source "${older.channel}" does not match protocol "${target.channel}"`);
    if (newer.channel !== target.channel || newer.channelId !== target.channelId)
      throw new TypeError(`migration target "${newer.channel}" does not match protocol "${target.channel}"`);
    if (!older.peers.includes(this.#role) || !newer.peers.includes(this.#role))
      throw new TypeError(`migration for "${target.channel}" does not include the provider role`);
    if (older.version.major + 1 !== newer.version.major)
      throw new TypeError(
        `migration for "${target.channel}" must connect consecutive majors, got ${older.version.major} to ${newer.version.major}`
      );
    if (newer.version.major > target.version.major)
      throw new TypeError(
        `migration target major ${newer.version.major} exceeds listener major ${target.version.major}`
      );
    if (newer.version.major === target.version.major && newer !== target)
      throw new TypeError(`final migration for "${target.channel}" must target the listener's protocol descriptor`);

    const major = older.version.major;

    if (this.#migrations.has(major)) throw new TypeError(`duplicate migration for "${target.channel}" major ${major}`);

    const previous = this.#migrations.get(major - 1);

    if (previous !== undefined && previous.newer !== older)
      throw new TypeError(`mismatched intermediate protocol descriptor for "${target.channel}" major ${major}`);

    const next = this.#migrations.get(major + 1);

    if (next !== undefined && newer !== next.older)
      throw new TypeError(
        `mismatched intermediate protocol descriptor for "${target.channel}" major ${newer.version.major}`
      );

    this.#migrations.set(major, migration);
  }

  #validateChain(): void {
    const native = this.#protocol.version.major;
    const minMajor = Math.min(...this.#migrations.keys());

    for (let major = minMajor; major < native; major++) {
      const step = this.#migrations.get(major);

      if (step === undefined)
        throw new TypeError(`missing migration for "${this.#protocol.channel}" major ${major} to ${major + 1}`);
      if (major + 1 < native) {
        const next = this.#migrations.get(major + 1);

        if (next === undefined)
          throw new TypeError(`missing migration for "${this.#protocol.channel}" major ${major + 1} to ${major + 2}`);
        if (step.newer !== next.older)
          throw new TypeError(
            `mismatched intermediate protocol descriptor for "${this.#protocol.channel}" major ${major + 1}`
          );
      } else if (step.newer !== this.#protocol) {
        throw new TypeError(
          `final migration for "${this.#protocol.channel}" must target the listener's protocol descriptor`
        );
      }
    }
  }
}
