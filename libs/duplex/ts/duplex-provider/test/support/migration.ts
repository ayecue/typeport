import { CORE, Role, type IMessage, type MessageSegment, type Protocol } from '@typeport/duplex-core';

import { Migration } from '../../src/index.js';

export function createProtocol(
  channel: string,
  channelId: number,
  major: number,
  peers: readonly [number, number] = [Role.Client, Role.Provider]
): Protocol {
  return {
    channel,
    channelId,
    version: { major, minor: 0 },
    core: CORE,
    versions: [{ fingerprint: major + 1 }],
    peers,
    messages: [[], []]
  };
}

export class StubMigration extends Migration {
  override getOlderType(): IMessage | undefined {
    return undefined;
  }

  override getNewerType(): IMessage | undefined {
    return undefined;
  }

  override rewrite(_segment: MessageSegment, _type: IMessage, value: unknown): unknown {
    return value;
  }
}
