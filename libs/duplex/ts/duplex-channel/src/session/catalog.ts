import type { AnyMessage, ErrorCode, IMessage, MessageSegment } from '@typeport/duplex-core';

/** Outcome of an inbound legacy message interception on a migrated session. */
export type InterceptResult =
  | { readonly kind: 'pass' }
  | { readonly kind: 'handled' }
  | { readonly kind: 'respondEnd'; readonly value: unknown }
  | { readonly kind: 'respondFailure'; readonly value: unknown }
  | {
      readonly kind: 'respondStream';
      readonly start?: unknown;
      readonly items: readonly unknown[];
      readonly end?: unknown;
    }
  | { readonly kind: 'reject'; readonly code: ErrorCode };

/** Resolves the remote message types that a session uses, and converts their values. */
export interface MessageCatalog {
  /** Whether the remote types are the local ones. */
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
  isIntercepted?(remoteType: IMessage): boolean;
  interceptInboundMessage?(remoteType: IMessage, message: AnyMessage): InterceptResult;
}
