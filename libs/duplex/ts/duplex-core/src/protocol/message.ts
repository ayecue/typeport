import type { Exchange, NoResponse, ReplyOf } from './exchange.js';
import { BODY, type FieldMetadata, type Tag } from '@typeport/typedef-core';

const DEFAULT_MESSAGE_LIMIT = 64 * 1024;
const ANY_ITEMS: readonly [number, number] = [0, Number.POSITIVE_INFINITY];

declare const SENDER: unique symbol;
declare const EXCHANGE: unique symbol;

export enum MessageSegment {
  Message = 0,
  MessageItem = 1,
  MessageEnd = 2,
  ResponseStart = 3,
  ResponseItem = 4,
  ResponseEnd = 5,
  Failure = 6
}

export abstract class Message<
  Sender extends number = number,
  Body extends object = object,
  X extends Exchange = NoResponse
> {
  declare readonly [SENDER]?: Sender;
  declare readonly [EXCHANGE]?: X;
  static readonly hasResponse: boolean = false;
  static readonly hasMessageStream: boolean = false;
  static readonly hasResponseStream: boolean = false;
  static readonly hasResponseStart: boolean = false;
  static readonly limit: number = DEFAULT_MESSAGE_LIMIT;
  static readonly messageItemRange: readonly [number, number] = ANY_ITEMS;
  static readonly messageItemSize: number | undefined = undefined;
  static readonly responseItemSize: number | undefined = undefined;
  static readonly responseItemRange: readonly [number, number] = ANY_ITEMS;

  static readonly docs: string | undefined = undefined;

  static readonly tags: readonly Tag[] = [];

  static readonly fields: readonly FieldMetadata[] = [];
  protected readonly [BODY]: Body;

  constructor(body: Body) {
    this[BODY] = body;
  }
}

export type AnyMessage = Message<number, object, Exchange>;

export interface IMessage<M extends AnyMessage = AnyMessage> {
  new (body: never): M;
  getSnapshotKey?(message: M): number;
  readonly id: number;
  readonly since: number;
  readonly sender: number;
  readonly hasResponse: boolean;
  readonly hasMessageStream: boolean;
  readonly hasResponseStream: boolean;
  readonly hasResponseStart: boolean;

  readonly timeout?: number;
  readonly limit: number;
  readonly messageItemRange: readonly [number, number];
  readonly messageItemSize: number | undefined;
  readonly responseItemSize: number | undefined;
  readonly responseItemRange: readonly [number, number];
  readonly tags: readonly Tag[];
  readonly fields: readonly FieldMetadata[];
}

export type ExchangeOf<M> = M extends { readonly [EXCHANGE]?: infer X } ? Exclude<X, undefined> : never;

export type Reply<M> = ReplyOf<ExchangeOf<M>>;
