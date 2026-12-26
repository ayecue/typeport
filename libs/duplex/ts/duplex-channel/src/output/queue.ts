import type { Bundle } from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';

import { ErrorCode, Requirement, Violation, type AnyMessage, type IMessage } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';

import type { CapacityAccess } from '@typeport/duplex-transport/endpoint';
import type { OutgoingFlow } from '../flows/outbound/flow.js';
import type { ChannelSettings } from '../configuration/settings.js';

export interface QueueItem {
  readonly type: IMessage;
  readonly body: Uint8Array;
  readonly bundle: Bundle;
  readonly flow: OutgoingFlow | undefined;
  readonly prompt?: boolean;
}

interface QueueSlot {
  readonly flow: OutgoingFlow | undefined;
  item?: QueueItem;
}

/** Messages sent before a connection exists. */
export class MessageQueue {
  #items: QueueSlot[] = [];
  #generation = Symbol();
  readonly #settings: ChannelSettings;
  readonly #capacity: Pick<CapacityAccess, 'refreshCapacity'>;

  constructor(settings: ChannelSettings, capacity: Pick<CapacityAccess, 'refreshCapacity'>) {
    this.#settings = settings;
    this.#capacity = capacity;
  }

  get size(): number {
    return this.#items.length;
  }

  get generation(): symbol {
    return this.#generation;
  }

  get first(): QueueItem | undefined {
    return this.#items[0]?.item;
  }

  enqueue(
    message: AnyMessage,
    type: IMessage,
    flow: OutgoingFlow | undefined,
    bundle: Bundle,
    prompt = false,
    bodyLimit = Infinity
  ): void {
    const settings = this.#settings;

    if (this.size >= settings.limits.queuedItems) throw ChannelError.reject(ErrorCode.Overload);

    // Reserve the position before the codec can enqueue a later message or deliver the Ack.
    const items = this.#items;
    const slot: QueueSlot = { flow };

    items.push(slot);
    try {
      const writer = new BinaryWriter();

      writer.validate(settings.validates);
      settings.codec.encodeMessage(message, writer);
      if (items !== this.#items || flow?.hasOutcome) return;
      if (writer.size > Math.min(bodyLimit, settings.getBodyLimit(type)))
        throw ChannelError.createInvalid(new Violation({ path: [], requirement: Requirement.Limit }));
      slot.item = { type, body: writer.copyBytes(), bundle, prompt, flow };
    } finally {
      if (!slot.item) {
        const index = items.indexOf(slot);

        if (index >= 0) items.splice(index, 1);
      }
    }
  }

  dequeue(): void {
    this.#items.shift();
  }

  withdraw(flow: OutgoingFlow): boolean {
    const index = this.#items.findIndex((item) => item.flow === flow);

    if (index < 0) return false;
    this.#items.splice(index, 1);
    this.#capacity.refreshCapacity();

    return true;
  }

  clear(): void {
    this.#items = [];
    this.#generation = Symbol();
  }
}
