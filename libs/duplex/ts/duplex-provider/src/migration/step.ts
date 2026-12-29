import type { IMessage, MessageSegment, Protocol, VersionNumber } from '@typeport/duplex-core';
import type { InterceptResult } from '@typeport/duplex-channel/endpoint';

export interface MigrationContext {
  readonly olderVersion: VersionNumber;
  readonly nativeVersion: VersionNumber;
}

export interface MigrationFactory<Older extends Protocol = Protocol, Newer extends Protocol = Protocol> {
  readonly older: Older;
  readonly newer: Newer;
  create(context: MigrationContext): Migration<Older, Newer>;
}

export type MigrationEntry<Older extends Protocol = Protocol, Newer extends Protocol = Protocol> =
  Migration<Older, Newer> | MigrationFactory<Older, Newer>;

export abstract class Migration<Older extends Protocol = Protocol, Newer extends Protocol = Protocol> {
  constructor(
    readonly older: Older,
    readonly newer: Newer
  ) {}

  abstract getOlderType(type: IMessage): IMessage | undefined;

  abstract getNewerType(type: IMessage): IMessage | undefined;

  abstract rewrite(segment: MessageSegment, type: IMessage, value: unknown): unknown;

  migrateOpen(value: unknown): unknown {
    return value;
  }

  migrateAck(value: unknown): unknown {
    return value;
  }

  migrateRefusal(value: unknown): unknown {
    return value;
  }

  isIntercepted(_type: IMessage): boolean {
    return false;
  }

  intercept(_type: IMessage, _message: unknown): InterceptResult {
    return { kind: 'pass' };
  }

  static perConnection<Older extends Protocol, Newer extends Protocol>(
    older: Older,
    newer: Newer,
    create: (context: MigrationContext) => Migration<Older, Newer>
  ): MigrationFactory<Older, Newer> {
    return { older, newer, create };
  }
}
