import { ChannelError } from '@typeport/duplex-transport';
import {
  MessageSegment,
  Role,
  type AckOf,
  type IMessage,
  type OpenOf,
  type Protocol,
  type RefusalOf
} from '@typeport/duplex-core';
import type { InterceptResult } from '@typeport/duplex-channel/endpoint';
import { Migration, type MigrationContext, type MigrationFactory } from './step.js';

type RewriteHandler<State> = (state: State, value: unknown) => unknown;
type InterceptHandler<State> = (state: State, message: unknown) => InterceptResult;

interface BuilderConfig<State> {
  readonly open: ((state: State, value: unknown) => unknown) | undefined;
  readonly ack: ((state: State, value: unknown) => unknown) | undefined;
  readonly refusal: ((state: State, value: unknown) => unknown) | undefined;
  readonly olderToNewer: ReadonlyMap<IMessage, IMessage>;
  readonly newerToOlder: ReadonlyMap<IMessage, IMessage>;
  readonly rewrites: ReadonlyMap<IMessage, ReadonlyMap<MessageSegment, RewriteHandler<State>>>;
  readonly intercepts: ReadonlyMap<IMessage, InterceptHandler<State>>;
}

class BuiltMigration<Older extends Protocol, Newer extends Protocol, State> extends Migration<Older, Newer> {
  readonly #state: State;
  readonly #config: BuilderConfig<State>;

  constructor(older: Older, newer: Newer, state: State, config: BuilderConfig<State>) {
    super(older, newer);
    this.#state = state;
    this.#config = config;
  }

  override getOlderType(type: IMessage): IMessage | undefined {
    return this.#config.newerToOlder.get(type);
  }

  override getNewerType(type: IMessage): IMessage | undefined {
    return this.#config.olderToNewer.get(type);
  }

  override migrateOpen(value: unknown): unknown {
    return this.#config.open === undefined ? value : this.#config.open(this.#state, value);
  }

  override migrateAck(value: unknown): unknown {
    return this.#config.ack === undefined ? value : this.#config.ack(this.#state, value);
  }

  override migrateRefusal(value: unknown): unknown {
    return this.#config.refusal === undefined ? value : this.#config.refusal(this.#state, value);
  }

  override isIntercepted(type: IMessage): boolean {
    return this.#config.intercepts.has(type);
  }

  override intercept(type: IMessage, message: unknown): InterceptResult {
    const handler = this.#config.intercepts.get(type);

    return handler === undefined ? { kind: 'pass' } : handler(this.#state, message);
  }

  override rewrite(segment: MessageSegment, type: IMessage, value: unknown): unknown {
    const handler = this.#config.rewrites.get(type)?.get(segment);

    if (handler === undefined) throw ChannelError.createUnavailable();

    return handler(this.#state, value);
  }
}

/**
 * Standalone typed builder for hand-written (stateless or per-connection stateful)
 * protocol migrations between any two majors (`Older -> Newer`, including multi-major jumps).
 */
export class MigrationBuilder<Older extends Protocol, Newer extends Protocol, State = undefined> {
  readonly #older: Older;
  readonly #newer: Newer;
  readonly #createState: (context: MigrationContext) => State;
  #open: ((state: State, value: unknown) => unknown) | undefined;
  #ack: ((state: State, value: unknown) => unknown) | undefined;
  #refusal: ((state: State, value: unknown) => unknown) | undefined;
  readonly #olderToNewer = new Map<IMessage, IMessage>();
  readonly #newerToOlder = new Map<IMessage, IMessage>();
  readonly #rewrites = new Map<IMessage, Map<MessageSegment, RewriteHandler<State>>>();
  readonly #intercepts = new Map<IMessage, InterceptHandler<State>>();

  private constructor(older: Older, newer: Newer, createState: (context: MigrationContext) => State) {
    this.#older = older;
    this.#newer = newer;
    this.#createState = createState;
  }

  static from<Older extends Protocol, Newer extends Protocol>(
    older: Older,
    newer: Newer
  ): MigrationBuilder<Older, Newer, undefined>;
  static from<Older extends Protocol, Newer extends Protocol, State>(
    older: Older,
    newer: Newer,
    createState: (context: MigrationContext) => State
  ): MigrationBuilder<Older, Newer, State>;
  static from<Older extends Protocol, Newer extends Protocol, State = undefined>(
    older: Older,
    newer: Newer,
    createState?: (context: MigrationContext) => State
  ): MigrationBuilder<Older, Newer, State> {
    return new MigrationBuilder(
      older,
      newer,
      (createState ?? (() => undefined as State)) as (context: MigrationContext) => State
    );
  }

  open(handler: (state: State, value: OpenOf<Older>) => OpenOf<Newer>): this {
    this.#open = handler as (state: State, value: unknown) => unknown;

    return this;
  }

  ack(handler: (state: State, value: AckOf<Newer>) => AckOf<Older>): this {
    this.#ack = handler as (state: State, value: unknown) => unknown;

    return this;
  }

  refusal(handler: (state: State, value: RefusalOf<Newer>) => RefusalOf<Older>): this {
    this.#refusal = handler as (state: State, value: unknown) => unknown;

    return this;
  }

  message<From extends IMessage, To extends IMessage>(
    olderType: IMessage,
    newerType: IMessage,
    handler: (state: State, message: InstanceType<From>) => InstanceType<To>
  ): this {
    this.#pair(olderType, newerType);

    const sourceType = olderType.sender === Role.Client ? olderType : newerType;

    this.#addRewrite(sourceType, MessageSegment.Message, handler as RewriteHandler<State>);

    return this;
  }

  segment<From = unknown, To = unknown>(
    olderType: IMessage,
    newerType: IMessage,
    segment: MessageSegment,
    handler: (state: State, value: From) => To
  ): this {
    this.#pair(olderType, newerType);

    const isUp = (olderType.sender === Role.Client) !== segment >= MessageSegment.ResponseStart;
    const sourceType = isUp ? olderType : newerType;

    this.#addRewrite(sourceType, segment, handler as RewriteHandler<State>);

    return this;
  }

  intercept<OlderMsg extends IMessage>(
    olderType: OlderMsg,
    handler: (state: State, message: InstanceType<OlderMsg>) => InterceptResult
  ): this {
    this.#intercepts.set(olderType, handler as InterceptHandler<State>);

    return this;
  }

  build(): MigrationFactory<Older, Newer> {
    const config: BuilderConfig<State> = {
      open: this.#open,
      ack: this.#ack,
      refusal: this.#refusal,
      olderToNewer: new Map(this.#olderToNewer),
      newerToOlder: new Map(this.#newerToOlder),
      rewrites: new Map([...this.#rewrites.entries()].map(([type, map]) => [type, new Map(map)])),
      intercepts: new Map(this.#intercepts)
    };
    const older = this.#older;
    const newer = this.#newer;
    const createState = this.#createState;

    return {
      older,
      newer,
      create: (context) => new BuiltMigration(older, newer, createState(context), config)
    };
  }

  #pair(olderType: IMessage, newerType: IMessage): void {
    this.#olderToNewer.set(olderType, newerType);
    this.#newerToOlder.set(newerType, olderType);
  }

  #addRewrite(type: IMessage, segment: MessageSegment, handler: RewriteHandler<State>): void {
    let map = this.#rewrites.get(type);

    if (map === undefined) {
      map = new Map();
      this.#rewrites.set(type, map);
    }

    map.set(segment, handler);
  }
}
