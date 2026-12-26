import type { IMessage, MessageSegment, AnyMessage } from '@typeport/duplex-core';

/** Resolves the message types that a session uses on the wire, and converts their values. */
export interface MessageCatalog {
  /** Whether the types on the wire are the local ones. */
  readonly isNative: boolean;
  selectMessages(localMessages: readonly (readonly IMessage[])[]): readonly (readonly IMessage[])[];
  getLocalType(remoteType: IMessage): IMessage;
  getRemoteType(localType: IMessage): IMessage;
  /** Resolves the type that decodes a segment. A response has the type of the local request. */
  getSegmentType(segment: MessageSegment, type: IMessage): IMessage;
  convertInbound(segment: MessageSegment, remoteType: IMessage, value: unknown): unknown;
  convertOutbound(segment: MessageSegment, localType: IMessage, value: unknown): unknown;
  convertInboundMessage(remoteType: IMessage, message: AnyMessage): AnyMessage;
  convertOutboundMessage(localType: IMessage, message: AnyMessage): AnyMessage;
}
