import type { AnyMessage, IMessage, MessageSegment } from '@typeport/duplex-core';
import type { MessageCatalog } from './catalog.js';

export class NativeCatalog implements MessageCatalog {
  static readonly INSTANCE = new NativeCatalog();

  readonly isNative = true;

  private constructor() {}

  selectMessages(localMessages: readonly (readonly IMessage[])[]): readonly (readonly IMessage[])[] {
    return localMessages;
  }

  getLocalType(remoteType: IMessage): IMessage {
    return remoteType;
  }

  getRemoteType(localType: IMessage): IMessage {
    return localType;
  }

  getSegmentType(_segment: MessageSegment, type: IMessage): IMessage {
    return type;
  }

  convertInbound(_segment: MessageSegment, _remoteType: IMessage, value: unknown): unknown {
    return value;
  }

  convertOutbound(_segment: MessageSegment, _localType: IMessage, value: unknown): unknown {
    return value;
  }

  convertInboundMessage(_remoteType: IMessage, message: AnyMessage): AnyMessage {
    return message;
  }

  convertOutboundMessage(_localType: IMessage, message: AnyMessage): AnyMessage {
    return message;
  }
}
