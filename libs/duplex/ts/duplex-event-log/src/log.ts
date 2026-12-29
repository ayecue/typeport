import { ErrorCode, type Role } from '@typeport/duplex-core';
import type { FailureCategory, HandshakeState } from '@typeport/duplex-transport';
import type { TransportEventSink, RouteEventSink } from '@typeport/duplex-transport/observation';
import type { LogConfiguration } from './factory.js';
import { type LogEvent, LogEventKind, LogLevel, type TransportEnd } from './event.js';

interface EventSlot {
  sequence: number;
  level: LogLevel;
  kind: LogEventKind;
  transport: string | undefined;
  channel: string | undefined;
  role: Role | undefined;
  sessionSequence: number | undefined;
  handshakeState: HandshakeState | undefined;
  reason: ErrorCode | undefined;
  failureCategory: FailureCategory | undefined;
  coreMajor: number | undefined;
  coreMinor: number | undefined;
  protocolMajor: number | undefined;
  protocolMinor: number | undefined;
}

/** Fixed-capacity circular log of scalar diagnostic fields with in-place slot reuse. */
export class EventLog implements TransportEventSink {
  readonly #transport: string;
  readonly #level: LogLevel;
  readonly #capacity: number;
  readonly #slots: EventSlot[];
  #readIndex = 0;
  #writeIndex = 0;
  #count = 0;
  #nextSequence = 0;
  #lostEvents = 0;
  #isSaturated = false;
  #isEnded = false;
  #endDetails: TransportEnd | undefined;

  constructor(configuration: LogConfiguration, transport: string) {
    this.#transport = transport;
    this.#level = configuration.level;
    this.#capacity = configuration.capacity;
    this.#slots = Array.from({ length: configuration.capacity }, () => EventLog.#createEmptySlot());
  }

  static #createEmptySlot(): EventSlot {
    return {
      sequence: 0,
      level: LogLevel.Warning,
      kind: LogEventKind.TransportError,
      transport: undefined,
      channel: undefined,
      role: undefined,
      sessionSequence: undefined,
      handshakeState: undefined,
      reason: undefined,
      failureCategory: undefined,
      coreMajor: undefined,
      coreMinor: undefined,
      protocolMajor: undefined,
      protocolMinor: undefined
    };
  }

  get level(): LogLevel {
    return this.#level;
  }

  get capacity(): number {
    return this.#capacity;
  }

  get unreadCount(): number {
    return this.#count;
  }

  get lostEvents(): number {
    return this.#lostEvents;
  }

  get isSaturated(): boolean {
    return this.#isSaturated;
  }

  get isEnded(): boolean {
    return this.#isEnded;
  }

  get endDetails(): TransportEnd | undefined {
    return this.#endDetails;
  }

  beginEnd(reason: ErrorCode, failureCategory: FailureCategory | undefined): void {
    this.#endDetails ??= Object.freeze({ reason, failureCategory });
  }

  finishEnd(): void {
    if (this.#isEnded || this.#endDetails === undefined) return;

    const { reason, failureCategory } = this.#endDetails;
    const isNormal = reason === ErrorCode.ClosedChannel && failureCategory === undefined;
    const level: LogLevel = isNormal ? LogLevel.Information : LogLevel.Warning;
    const kind: LogEventKind = isNormal ? LogEventKind.TransportEnd : LogEventKind.TransportError;

    this.#append(level, kind, this.#transport, undefined, undefined, undefined, undefined, reason, failureCategory);
    this.#isEnded = true;
  }

  createRoute(channel: string, role: Role): RouteEventSink {
    // Transport connection IDs can repeat. The registration owns the sequence even when activation events are filtered.
    let sequence = 0;

    return {
      recordSessionActivation: (coreMajor, coreMinor, protocolMajor, protocolMinor) => {
        if (this.#isEnded) return;
        sequence = this.#increment(sequence);
        this.#append(
          LogLevel.Information,
          LogEventKind.SessionActivation,
          undefined,
          channel,
          role,
          sequence,
          undefined,
          undefined,
          undefined,
          coreMajor,
          coreMinor,
          protocolMajor,
          protocolMinor
        );
      },
      recordSessionEnd: (reason) => {
        this.#append(
          LogLevel.Information,
          LogEventKind.SessionEnd,
          undefined,
          channel,
          role,
          sequence,
          undefined,
          reason
        );
      },
      recordChannelClosure: (reason, isLocalOverload) => {
        const level = isLocalOverload ? LogLevel.Warning : LogLevel.Information;
        const kind = isLocalOverload ? LogEventKind.ChannelClosureForOverload : LogEventKind.ChannelClosure;

        this.#append(level, kind, undefined, channel, role, sequence, undefined, reason);
      },
      recordHandshakeFailure: (state, reason) => {
        this.#append(
          LogLevel.Warning,
          LogEventKind.HandshakeFailure,
          undefined,
          channel,
          role,
          undefined,
          state,
          reason
        );
      },
      recordHandshakeRefusal: (state, reason) => {
        this.#append(
          LogLevel.Warning,
          LogEventKind.HandshakeRefusal,
          undefined,
          channel,
          role,
          undefined,
          state,
          reason
        );
      },
      recordHealthDegradation: () => {
        this.#append(
          LogLevel.Warning,
          LogEventKind.HealthDegradation,
          undefined,
          channel,
          role,
          sequence,
          undefined,
          undefined
        );
      },
      recordHealthRecovery: () => {
        this.#append(
          LogLevel.Information,
          LogEventKind.HealthRecovery,
          undefined,
          channel,
          role,
          sequence,
          undefined,
          undefined
        );
      }
    };
  }

  readEvents(limit: number): LogEvent[] {
    if (!Number.isInteger(limit) || limit < 0) throw new RangeError('log read limit must be a non-negative integer');

    const count = Math.min(limit, this.#count);

    if (count === 0) return [];

    const events = new Array<LogEvent>(count);
    const capacity = this.#capacity;
    const slots = this.#slots;

    for (let index = 0; index < count; index++) {
      const slot = slots[this.#readIndex]!;

      events[index] = EventLog.#detachSlot(slot);
      this.#readIndex = (this.#readIndex + 1) % capacity;
      this.#count--;
    }

    return events;
  }

  #accepts(level: LogLevel): boolean {
    return this.#level === LogLevel.Information || level === LogLevel.Warning;
  }

  #append(
    level: LogLevel,
    kind: LogEventKind,
    transport: string | undefined,
    channel: string | undefined,
    role: Role | undefined,
    sessionSequence: number | undefined,
    handshakeState: HandshakeState | undefined,
    reason: ErrorCode | undefined,
    failureCategory?: FailureCategory,
    coreMajor?: number,
    coreMinor?: number,
    protocolMajor?: number,
    protocolMinor?: number
  ): void {
    if (this.#isEnded || !this.#accepts(level)) return;

    const capacity = this.#capacity;

    if (this.#count === capacity) {
      this.#readIndex = (this.#readIndex + 1) % capacity;
      this.#lostEvents = this.#increment(this.#lostEvents);
    } else this.#count++;

    const slot = this.#slots[this.#writeIndex]!;

    this.#nextSequence = this.#increment(this.#nextSequence);
    slot.sequence = this.#nextSequence;
    slot.level = level;
    slot.kind = kind;
    slot.transport = transport;
    slot.channel = channel;
    slot.role = role;
    slot.sessionSequence = sessionSequence;
    slot.handshakeState = handshakeState;
    slot.reason = reason;
    slot.failureCategory = failureCategory;
    slot.coreMajor = coreMajor;
    slot.coreMinor = coreMinor;
    slot.protocolMajor = protocolMajor;
    slot.protocolMinor = protocolMinor;
    this.#writeIndex = (this.#writeIndex + 1) % capacity;
  }

  #increment(current: number): number {
    if (current >= Number.MAX_SAFE_INTEGER) {
      this.#isSaturated = true;

      return Number.MAX_SAFE_INTEGER;
    }

    return current + 1;
  }

  static #detachSlot(slot: EventSlot): LogEvent {
    return {
      sequence: slot.sequence,
      level: slot.level,
      kind: slot.kind,
      transport: slot.transport,
      channel: slot.channel,
      role: slot.role,
      sessionSequence: slot.sessionSequence,
      handshakeState: slot.handshakeState,
      reason: slot.reason,
      failureCategory: slot.failureCategory,
      coreVersion: slot.coreMajor === undefined ? undefined : { major: slot.coreMajor, minor: slot.coreMinor! },
      protocolVersion:
        slot.protocolMajor === undefined ? undefined : { major: slot.protocolMajor, minor: slot.protocolMinor! }
    };
  }
}
