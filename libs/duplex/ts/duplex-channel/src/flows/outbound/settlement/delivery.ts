import type { BinaryReader } from '@typeport/typecast-binary';

import type { ErrorCode, Violation, MessageSegment } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { Session } from '../../../session/identity.js';

import type { OutgoingFlow } from '../flow.js';
import type { OutgoingState } from '../state.js';
import { ResponseDecoder } from './decoder.js';

/** Received segments wait behind earlier work. A final delivery ends the exchange once its turn comes. */
export class DeliveryPendingState implements OutgoingState {
  readonly #finalDelivery: (() => void) | undefined;

  constructor(finalDelivery?: () => void) {
    this.#finalDelivery = finalDelivery;
  }

  get isAwaitingResponse(): boolean {
    return this.#finalDelivery === undefined;
  }

  startDispatch(): void {}

  finishDispatch(): void {}

  handleResponse(flow: OutgoingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void {
    if (!this.isAwaitingResponse) return;
    ResponseDecoder.receiveSegment(flow, segment, body, session);
  }

  handleRejection(flow: OutgoingFlow, code: ErrorCode, violation: Violation | undefined): void {
    if (!this.isAwaitingResponse) return;
    ResponseDecoder.receiveRejection(flow, code, violation);
  }

  handleCredit(flow: OutgoingFlow, count: number): void {
    if (!this.isAwaitingResponse) return;
    flow.outbox?.grant(count);
  }

  settleDelivery(): void {
    this.#finalDelivery?.();
  }

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    if (!this.isAwaitingResponse) return;
    flow.cancelWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }
}
