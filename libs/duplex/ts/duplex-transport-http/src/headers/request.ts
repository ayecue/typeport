import { Sequence } from '../codec/sequence.js';
import { TransportId } from './transport-id.js';

export const TRANSPORT_HEADER = 'duplex-transport';
export const RECEIVED_HEADER = 'duplex-received';
export const BATCHES_CONTENT_TYPE = 'application/octet-stream';
export const EVENTS_CONTENT_TYPE = 'text/event-stream';

/** Hosts join repeated headers with a comma, which makes either value invalid. */
export class RequestHeaders {
  readonly hasTransport: boolean;
  /** `undefined` without the header or if its value is invalid. */
  readonly transportId: string | undefined;
  readonly lastBatch: bigint;
  /** False without the header or if its value is invalid. A valid zero is an acknowledgement. */
  readonly hasAcknowledgement: boolean;

  constructor(transport: string | undefined, acknowledgement: string | undefined) {
    const lastBatch = acknowledgement === undefined ? undefined : Sequence.parse(acknowledgement);

    this.hasTransport = transport !== undefined;
    this.transportId = transport === undefined ? undefined : TransportId.parse(transport);
    this.lastBatch = lastBatch ?? 0n;
    this.hasAcknowledgement = lastBatch !== undefined;
  }
}
