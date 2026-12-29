import { ErrorCode } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { FrameReader } from '@typeport/duplex-transport/endpoint';
import type { Connection } from '../connection/lifecycle.js';
import type { IncomingFlowTable } from '../flows/inbound/table.js';
import type { OutgoingFlowTable } from '../flows/outbound/table.js';
import type { ChannelOutput } from '../output/frames.js';

/** Applies the message limit to complete and fragmented frames. */
export class FrameLimits {
  readonly #maxMessage: number;
  readonly #connection: Connection;
  readonly #incomingFlows: IncomingFlowTable;
  readonly #outgoingFlows: OutgoingFlowTable;
  readonly #output: ChannelOutput;

  constructor(
    maxMessage: number,
    connection: Connection,
    incomingFlows: IncomingFlowTable,
    outgoingFlows: OutgoingFlowTable,
    output: ChannelOutput
  ) {
    this.#maxMessage = maxMessage;
    this.#connection = connection;
    this.#incomingFlows = incomingFlows;
    this.#outgoingFlows = outgoingFlows;
    this.#output = output;
  }

  accepts(kind: FrameKind, length: number): boolean {
    return length <= this.#maxMessage || FrameReader.isControl(kind);
  }

  refuse(connection: number | undefined, kind: FrameKind, id: number | undefined): void {
    const session = connection === undefined ? undefined : this.#connection.findSession(connection);

    if (session === undefined || id === undefined) return;
    switch (kind) {
      case FrameKind.Message:
        if (this.#incomingFlows.get(id) !== undefined) return;

        return this.#output.writeRejection(session, id, ErrorCode.Overload);
      case FrameKind.MessageItem:
      case FrameKind.MessageItems:
      case FrameKind.MessageEnd:
        return this.#incomingFlows.get(id)?.rejectAndCancel(ErrorCode.Overload);
      case FrameKind.ResponseStart:
      case FrameKind.ResponseItem:
      case FrameKind.ResponseItems: {
        const flow = this.#outgoingFlows.get(id);

        // A response can belong only to a request that has committed.
        if (flow?.isAwaitingResponse === true) flow.cancel(ErrorCode.Overload);

        return;
      }

      case FrameKind.ResponseEnd:
      case FrameKind.Failure:
        return this.#outgoingFlows.get(id)?.handleRejection(ErrorCode.Overload);
      default:
        return;
    }
  }
}
