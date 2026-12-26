import { MessageSegment, type IMessage } from '@typeport/duplex-core';
import type { AnyMessage, MessageCatalog } from '@typeport/duplex-channel/endpoint';
import { MigrationCodec } from './codec.js';
import type { MigrationPath } from './path.js';

/** Converts between the local major and the older major of the client. */
export class MigrationCatalog implements MessageCatalog {
  readonly isNative = false;
  readonly #codec: MigrationCodec;
  readonly #path: MigrationPath;

  constructor(path: MigrationPath) {
    this.#path = path;
    this.#codec = new MigrationCodec(path.migrations);
  }

  selectMessages(): readonly (readonly IMessage[])[] {
    return this.#path.oldestProtocol.messages;
  }

  getLocalType(remoteType: IMessage): IMessage {
    return this.#path.getNewestType(remoteType);
  }

  getRemoteType(localType: IMessage): IMessage {
    return this.#path.getOldestType(localType);
  }

  getSegmentType(segment: MessageSegment, type: IMessage): IMessage {
    return segment >= MessageSegment.ResponseStart ? this.#path.getOldestType(type) : type;
  }

  convertInbound(segment: MessageSegment, remoteType: IMessage, value: unknown): unknown {
    return this.#codec.migrateUp(segment, remoteType, value);
  }

  convertOutbound(segment: MessageSegment, localType: IMessage, value: unknown): unknown {
    return this.#codec.migrateDown(segment, localType, value);
  }

  convertInboundMessage(remoteType: IMessage, message: AnyMessage): AnyMessage {
    return this.#codec.migrateUp(MessageSegment.Message, remoteType, message) as AnyMessage;
  }

  convertOutboundMessage(localType: IMessage, message: AnyMessage): AnyMessage {
    return this.#codec.migrateDown(MessageSegment.Message, localType, message) as AnyMessage;
  }
}
