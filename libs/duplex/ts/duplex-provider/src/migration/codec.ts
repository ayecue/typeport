import { ChannelError } from '@typeport/duplex-transport';
import type { IMessage, MessageSegment } from '@typeport/duplex-core';
import type { InterceptResult } from '@typeport/duplex-channel/endpoint';
import type { Migration } from './step.js';

export class MigrationCodec {
  readonly #migrations: readonly Migration[];

  constructor(migrations: readonly Migration[]) {
    this.#migrations = migrations;
  }

  getNewestType(type: IMessage): IMessage {
    let current = type;

    for (const migration of this.#migrations) {
      const newer = migration.getNewerType(current);

      if (newer === undefined) throw ChannelError.createUnavailable();
      current = newer;
    }

    return current;
  }

  getOldestType(type: IMessage): IMessage {
    let current = type;

    for (let index = this.#migrations.length - 1; index >= 0; index--) {
      const older = this.#migrations[index]!.getOlderType(current);

      if (older === undefined) throw ChannelError.createUnavailable();
      current = older;
    }

    return current;
  }

  migrateOpen(value: unknown): unknown {
    let current = value;

    for (const migration of this.#migrations) current = migration.migrateOpen?.(current) ?? current;

    return current;
  }

  migrateAck(value: unknown): unknown {
    let current = value;

    for (let index = this.#migrations.length - 1; index >= 0; index--) {
      const migration = this.#migrations[index]!;

      current = migration.migrateAck?.(current) ?? current;
    }

    return current;
  }

  migrateRefusal(value: unknown): unknown {
    let current = value;

    for (let index = this.#migrations.length - 1; index >= 0; index--) {
      const migration = this.#migrations[index]!;

      current = migration.migrateRefusal?.(current) ?? current;
    }

    return current;
  }

  isIntercepted(type: IMessage): boolean {
    return this.#migrations[0]?.isIntercepted?.(type) ?? false;
  }

  intercept(type: IMessage, message: unknown): InterceptResult {
    return this.#migrations[0]?.intercept?.(type, message) ?? { kind: 'pass' };
  }

  migrateUp(segment: MessageSegment, type: IMessage, value: unknown): unknown {
    let current = type;
    let rewrittenValue = value;

    for (const migration of this.#migrations) {
      rewrittenValue = migration.rewrite(segment, current, rewrittenValue);

      const newer = migration.getNewerType(current);

      if (newer === undefined) throw ChannelError.createUnavailable();
      current = newer;
    }

    return rewrittenValue;
  }

  migrateDown(segment: MessageSegment, type: IMessage, value: unknown): unknown {
    let current = type;
    let rewrittenValue = value;

    for (let index = this.#migrations.length - 1; index >= 0; index--) {
      const migration = this.#migrations[index]!;

      rewrittenValue = migration.rewrite(segment, current, rewrittenValue);

      const older = migration.getOlderType(current);

      if (older === undefined) throw ChannelError.createUnavailable();
      current = older;
    }

    return rewrittenValue;
  }
}
