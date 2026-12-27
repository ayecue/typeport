import type { ChannelMetrics } from '@typeport/duplex-metrics-channel';
import type { TransportMetrics } from '@typeport/duplex-metrics-transport';

type MeasuredField<Snapshot> = Exclude<
  {
    [Field in keyof Snapshot]-?: NonNullable<Snapshot[Field]> extends number | boolean ? Field : never;
  }[keyof Snapshot],
  'gaugesAtTeardownStart' | 'isSaturated' | 'state'
>;

export type TransportField = Exclude<MeasuredField<TransportMetrics>, 'endReason' | 'failureCategory'>;

/** Without enum fields and `sessionSequence`, which repeats `sessionsStarted`. */
export type ChannelField = Exclude<
  MeasuredField<ChannelMetrics>,
  'role' | 'handshakeState' | 'closeReason' | 'health' | 'sessionSequence'
>;

export enum InstrumentKind {
  Counter,
  Gauge
}

export enum InstrumentUnit {
  Count,
  Bytes
}

export interface InstrumentDefinition {
  readonly name?: string;
  readonly kind: InstrumentKind;
  readonly unit: InstrumentUnit;
  readonly description: string;
}

export type InstrumentTable<Field extends string> = Readonly<Record<Field, InstrumentDefinition>>;

export const TRANSPORT_INSTRUMENTS: InstrumentTable<TransportField> = {
  recordsReceived: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Records received from drivers'
  },
  bytesReceived: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Bytes,
    description: 'Bytes received from drivers'
  },
  recordsSubmitted: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Records submitted to drivers'
  },
  bytesSubmitted: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Bytes,
    description: 'Bytes submitted to drivers'
  },
  recordsCompleted: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Records whose tracked write completed'
  },
  submissionFailures: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Failed writes reported by drivers'
  },
  invalidBatches: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Received batches that could not be read'
  },
  malformedSlices: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Received slices that could not be read'
  },
  unroutedSlices: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Received slices without an attached channel'
  },
  capacityRequests: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Requests to wait for write capacity'
  },
  readPauses: { kind: InstrumentKind.Counter, unit: InstrumentUnit.Count, description: 'Times that reads were paused' },
  orderedBytes: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Bytes,
    description: 'Ordered output waiting for submission'
  },
  reservedBytes: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Bytes,
    description: 'Output capacity reserved by writers'
  },
  pendingStrategyBytes: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Bytes,
    description: 'Output pending in delivery strategies'
  },
  driverBytesLastObserved: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Bytes,
    description: 'Bytes queued in drivers at their latest capacity check'
  },
  submittedRecordPending: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Transports with an unfinished write'
  },
  waitingForCapacity: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Transports waiting for write capacity'
  },
  readPauseActive: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Transports whose reads are paused'
  },
  readyDispatchWork: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Received items ready for dispatch'
  },
  attachedChannels: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Channels attached to transports'
  }
};

export const CHANNEL_INSTRUMENTS: InstrumentTable<ChannelField> = {
  sessionsStarted: { kind: InstrumentKind.Counter, unit: InstrumentUnit.Count, description: 'Sessions started' },
  sessionsEnded: { kind: InstrumentKind.Counter, unit: InstrumentUnit.Count, description: 'Sessions ended' },
  overloadReturns: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Messages refused because a limit was reached'
  },
  overloadCloses: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Channels closed because a limit was reached'
  },
  invalidNotifications: {
    kind: InstrumentKind.Counter,
    unit: InstrumentUnit.Count,
    description: 'Received notifications that were invalid'
  },
  preconnectionMessages: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Messages waiting for a connection'
  },
  outboundRequests: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Outbound requests in progress'
  },
  inboundRequests: {
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Inbound requests in progress'
  },
  awaitingCredit: {
    name: 'waiting_for_credit',
    kind: InstrumentKind.Gauge,
    unit: InstrumentUnit.Count,
    description: 'Stream writers waiting for receiver credit'
  }
};
