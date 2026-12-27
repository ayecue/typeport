import { ValueKind, Tag } from '@typeport/typedef-core';
import { describe, expect, expectTypeOf, it } from 'vitest';

import {
  ExchangeKind,
  Message,
  MessageSegment,
  type Exchange,
  type ExchangeOf,
  type IMessage,
  type NoResponse,
  type Reply,
  type ReplyOf,
  type StreamExchange,
  type StreamResponse,
  type ValueResponse
} from '../../src/index.js';
import { KeyedPing, Ping, PingReply } from '../support/message.js';

describe('Message contracts', () => {
  it('should assign fixed ordinals to message segments exchange kinds and handshake values', () => {
    expect(MessageSegment.Message).toBe(0);
    expect(MessageSegment.MessageItem).toBe(1);
    expect(MessageSegment.MessageEnd).toBe(2);
    expect(MessageSegment.ResponseStart).toBe(3);
    expect(MessageSegment.ResponseItem).toBe(4);
    expect(MessageSegment.ResponseEnd).toBe(5);
    expect(MessageSegment.Failure).toBe(6);

    expect(ExchangeKind.None).toBe(0);
    expect(ExchangeKind.Value).toBe(1);
    expect(ExchangeKind.ResponseStream).toBe(2);
    expect(ExchangeKind.MessageStream).toBe(3);
  });

  it('should apply default static metadata to message subclasses without leaking overrides', () => {
    class Plain extends Message<0, { value: number }> {
      static readonly id = 0;
      static readonly since = 0;
      static readonly sender = 0;
    }

    const messageType: IMessage<Plain> = Plain;

    expect(messageType.hasResponse).toBe(false);
    expect(messageType.hasMessageStream).toBe(false);
    expect(messageType.hasResponseStream).toBe(false);
    expect(messageType.hasResponseStart).toBe(false);
    expect(messageType.limit).toBe(64 * 1024);
    expect(messageType.messageItemRange).toEqual([0, Number.POSITIVE_INFINITY]);
    expect(messageType.responseItemRange).toEqual([0, Number.POSITIVE_INFINITY]);
    expect(messageType.messageItemSize).toBeUndefined();
    expect(messageType.responseItemSize).toBeUndefined();
    expect(messageType.timeout).toBeUndefined();
    expect(Plain.docs).toBeUndefined();
    expect(messageType.tags).toEqual([]);
    expect(messageType.fields).toEqual([]);

    expect(Ping.limit).toBe(1024);
    expect(Plain.limit).toBe(64 * 1024);
    expect(Message.limit).toBe(64 * 1024);
  });

  it('should store constructor bodies by reference and expose snapshot keys', () => {
    const body = { text: 'hello' };
    const first = new Ping(body);
    const second = new Ping({ text: 'other' });

    expect(first.body).toBe(body);
    expect(first.text).toBe('hello');
    expect(second.text).toBe('other');

    body.text = 'mutated';
    expect(first.text).toBe('mutated');
    expect(KeyedPing.getSnapshotKey(new KeyedPing({ id: 77 }))).toBe(77);

    const keyedType: IMessage<KeyedPing> = KeyedPing;

    expect(keyedType.getSnapshotKey?.(new KeyedPing({ id: 3 }))).toBe(3);
  });

  it('should isolate per class tags and field metadata on subclasses', () => {
    const tag = new Tag('snapshot');
    const fields = [{ name: 'id', property: 'id', type: { kind: ValueKind.Number }, tags: [tag] }] as const;

    class TaggedMessage extends Message<0, { id: number }> {
      static override readonly tags = [tag];
      static override readonly fields = fields;
    }

    expect(TaggedMessage.tags).toEqual([tag]);
    expect(TaggedMessage.fields).toEqual(fields);
    expect(Message.tags).toEqual([]);
    expect(Message.fields).toEqual([]);
    expect(fields[0]!.tags[0]).toBeInstanceOf(Tag);
  });

  it('should extract reply types for every exchange shape and nested streams', () => {
    type Query = ExchangeOf<PingReply>;
    type NestedStream = StreamExchange<string, number, StreamResponse<unknown, boolean, string>>;
    type ValueStream = StreamExchange<string, number, ValueResponse<number>>;

    expectTypeOf<Query>().toEqualTypeOf<ValueResponse<string, 'bad'>>();
    expectTypeOf<Reply<PingReply>>().toEqualTypeOf<string>();
    expectTypeOf<Reply<Ping>>().toEqualTypeOf<void>();
    expectTypeOf<ReplyOf<NoResponse>>().toEqualTypeOf<void>();
    expectTypeOf<ReplyOf<ValueResponse<undefined>>>().toEqualTypeOf<undefined>();
    expectTypeOf<ReplyOf<StreamResponse<'start', 'end', 'item', 'fail'>>>().toEqualTypeOf<'end'>();
    expectTypeOf<ReplyOf<ValueStream>>().toEqualTypeOf<number>();
    expectTypeOf<ReplyOf<NestedStream>>().toEqualTypeOf<boolean>();
    expectTypeOf<NoResponse['kind']>().toEqualTypeOf<ExchangeKind.None>();
    expectTypeOf<Exchange['kind']>().toEqualTypeOf<ExchangeKind>();

    const exchange: Exchange = { kind: ExchangeKind.Value, response: 'ok', failure: undefined };

    expect(exchange.kind).toBe(ExchangeKind.Value);
    expect(new PingReply({ question: 'why' }).question).toBe('why');
  });
});
