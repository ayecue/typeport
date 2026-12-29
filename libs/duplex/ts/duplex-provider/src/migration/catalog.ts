import { MessageSegment, type IMessage, type Protocol } from '@typeport/duplex-core';
import type { AnyMessage, InterceptResult, MessageCatalog } from '@typeport/duplex-channel/endpoint';
import { MigrationCodec } from './codec.js';
import type { Migration } from './step.js';

/** Converts between the local major and the older major of the client. */
export class MigrationCatalog implements MessageCatalog {
  readonly isNative = false;
  readonly oldestProtocol: Protocol;
  readonly #codec: MigrationCodec;

  constructor(oldestProtocol: Protocol, migrations: readonly Migration[]) {
    this.oldestProtocol = oldestProtocol;
    this.#codec = new MigrationCodec(migrations);
  }

  migrateOpen(value: unknown): unknown {
    return this.#codec.migrateOpen(value);
  }

  migrateAck(value: unknown): unknown {
    return this.#codec.migrateAck(value);
  }

  migrateRefusal(value: unknown): unknown {
    return this.#codec.migrateRefusal(value);
  }

  selectMessages(): readonly (readonly IMessage[])[] {
    return this.oldestProtocol.messages;
  }

  isIntercepted(remoteType: IMessage): boolean {
    return this.#codec.isIntercepted(remoteType);
  }

  interceptInboundMessage(remoteType: IMessage, message: AnyMessage): InterceptResult {
    return this.#codec.intercept(remoteType, message);
  }

  getLocalType(remoteType: IMessage): IMessage {
    if (this.#codec.isIntercepted(remoteType)) return remoteType;

    return this.#codec.getNewestType(remoteType);
  }

  getRemoteType(localType: IMessage): IMessage {
    if (this.#codec.isIntercepted(localType)) return localType;

    return this.#codec.getOldestType(localType);
  }

  getSegmentType(segment: MessageSegment, type: IMessage): IMessage {
    if (this.#codec.isIntercepted(type)) return type;

    return segment >= MessageSegment.ResponseStart ? this.#codec.getOldestType(type) : type;
  }

  convertInbound(segment: MessageSegment, remoteType: IMessage, value: unknown): unknown {
    return this.#codec.migrateUp(segment, remoteType, value);
  }

  convertOutbound(segment: MessageSegment, localType: IMessage, value: unknown): unknown {
    if (this.#codec.isIntercepted(localType)) return value;

    return this.#codec.migrateDown(segment, localType, value);
  }

  convertInboundMessage(remoteType: IMessage, message: AnyMessage): AnyMessage {
    return this.#codec.migrateUp(MessageSegment.Message, remoteType, message) as AnyMessage;
  }

  convertOutboundMessage(localType: IMessage, message: AnyMessage): AnyMessage {
    return this.#codec.migrateDown(MessageSegment.Message, localType, message) as AnyMessage;
  }
}
