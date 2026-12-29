import { Health } from '@typeport/duplex-channel';
import type { ErrorCode, Role } from '@typeport/duplex-core';
import type { ChannelGauges, ChannelObserver } from '@typeport/duplex-channel/observation';
import { type ChannelMetrics, SampleState } from './snapshot.js';

export class ChannelMetricsState implements ChannelObserver {
  readonly #channel: string;
  readonly #role: Role;
  #state: SampleState = SampleState.Live;
  #closeReason: ErrorCode | undefined;
  #health = Health.Healthy;
  #isSaturated = false;
  #sessionsStarted = 0;
  #sessionsEnded = 0;
  #overloadReturns = 0;
  #overloadCloses = 0;
  #invalidNotifications = 0;
  #teardownGauges: ChannelGauges | undefined;

  constructor(channel: string, role: Role) {
    this.#channel = channel;
    this.#role = role;
  }

  get state(): SampleState {
    return this.#state;
  }

  recordSessionStart(): void {
    if (this.#state === SampleState.End) return;
    this.#health = Health.Healthy;
    this.#sessionsStarted = this.#increment(this.#sessionsStarted);
  }

  recordSessionEnd(): void {
    if (this.#state === SampleState.End) return;
    if (this.#state === SampleState.Live) this.#health = Health.Healthy;
    this.#sessionsEnded = this.#increment(this.#sessionsEnded);
  }

  recordHealth(health: Health): void {
    if (this.#state !== SampleState.Live) return;
    this.#health = health;
  }

  recordOverloadReturn(): void {
    if (this.#state === SampleState.End) return;
    this.#overloadReturns = this.#increment(this.#overloadReturns);
  }

  recordOverloadClose(): void {
    if (this.#state === SampleState.End) return;
    this.#overloadCloses = this.#increment(this.#overloadCloses);
  }

  recordInvalidNotification(): void {
    if (this.#state === SampleState.End) return;
    this.#invalidNotifications = this.#increment(this.#invalidNotifications);
  }

  beginEnd(reason: ErrorCode, gauges: ChannelGauges): void {
    if (this.#state !== SampleState.Live) return;
    this.#state = SampleState.EndTransition;
    this.#closeReason = reason;
    this.#teardownGauges = gauges;
  }

  finishEnd(): void {
    if (this.#state !== SampleState.EndTransition) return;
    this.#state = SampleState.End;
  }

  createSnapshot(liveGauges: ChannelGauges | undefined): ChannelMetrics {
    const isFinalizing = this.#state === SampleState.EndTransition || this.#state === SampleState.End;
    let state: SampleState = this.#state;

    if (!isFinalizing) state = liveGauges === undefined ? SampleState.Detached : SampleState.Live;

    const gauges = isFinalizing ? this.#teardownGauges : liveGauges;

    return {
      channel: this.#channel,
      role: this.#role,
      state,
      gaugesAtTeardownStart: isFinalizing,
      closeReason: this.#closeReason,
      sessionSequence: this.#sessionsStarted,
      isSaturated: this.#isSaturated,
      sessionsStarted: this.#sessionsStarted,
      sessionsEnded: this.#sessionsEnded,
      overloadReturns: this.#overloadReturns,
      overloadCloses: this.#overloadCloses,
      invalidNotifications: this.#invalidNotifications,
      handshakeState: gauges?.handshakeState,
      health: gauges === undefined ? undefined : this.#health,
      preconnectionMessages: gauges?.preconnectionMessages,
      outboundRequests: gauges?.outboundRequests,
      inboundRequests: gauges?.inboundRequests,
      awaitingCredit: gauges?.awaitingCredit
    };
  }

  #increment(current: number): number {
    if (current >= Number.MAX_SAFE_INTEGER) {
      this.#isSaturated = true;

      return Number.MAX_SAFE_INTEGER;
    }

    return current + 1;
  }
}
