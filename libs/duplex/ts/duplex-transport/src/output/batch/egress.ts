import { RoutePlan, Bundle, MAX_BUFFERED_BYTES, type OrderedPlanner } from '@typeport/duplex-strategy';
import { BatchPlanner } from '@typeport/duplex-strategy-batch';

import { ErrorCode } from '@typeport/duplex-core';
import type { RecordCapacity } from '../../driver/contract.js';
import { ChannelError } from '../../errors/channel.js';
import { NO_LIMIT, type FrameEncoder } from '../../frame/encoder.js';
import { Route } from '../../frame/route.js';
import type { DeliveryRegistry } from '../delivery/registry.js';
import { BatchEncoding } from './encoding.js';
import { Outbox } from './outbox.js';

export type SendBatch = (batch: Uint8Array) => void;
export type GetRecordCapacity = () => RecordCapacity | undefined;

interface DeferredRecord {
  readonly outboxes: readonly Outbox[];
  readonly isDelivery: boolean;
}

export class Egress {
  readonly #outboxes = new Map<number, Outbox>();
  readonly #readyOutboxes: Outbox[] = [];
  readonly #encoding = new BatchEncoding();
  readonly #planner = Egress.#createPlanner();
  #pendingBytes = 0;
  #preferOrdered = false;
  /**
   * A planned record that waits for the driver. The planner's slices refer to its unsent ranges, so a later write can
   * extend a run without enlarging the record.
   */
  #deferredRecord: DeferredRecord | undefined;
  #flushByteThreshold = this.#planner.targetBytes;
  #currentOutbox: Outbox | undefined;
  #currentRoute: Route | undefined;
  #currentBundle: number = Bundle.getId(Bundle.COMMON);
  #frameStart = 0;
  #maxFrameLength = NO_LIMIT;
  delivery: DeliveryRegistry | undefined;

  static #createPlanner(): OrderedPlanner<Route, Outbox> {
    return new BatchPlanner<Route, Outbox>();
  }

  get pendingBytes(): number {
    return this.#pendingBytes;
  }

  /** A codec can run user code that writes again. The open frame's bytes must not move until it's committed. */
  get isEncoding(): boolean {
    return this.#currentRoute !== undefined;
  }

  get isFull(): boolean {
    return this.#pendingBytes >= this.#flushByteThreshold;
  }

  get isEmpty(): boolean {
    return this.#pendingBytes === 0;
  }

  get hasDeferredRecord(): boolean {
    return this.#deferredRecord !== undefined;
  }

  hasOutput(peer: number): boolean {
    return this.#outboxes.get(peer)?.isEmpty === false;
  }

  hasCapacity(queuedBytes: number): boolean {
    return (
      !this.isEncoding && this.#pendingBytes + queuedBytes + (this.delivery?.pendingBytes ?? 0) < MAX_BUFFERED_BYTES
    );
  }

  /** Decides for all slices of a relayed batch. An empty output admits any batch, since nothing else could drain. */
  canForward(queuedBytes: number, batchSize: number): boolean {
    if (this.isEncoding) return false;

    const outputBytes = this.#pendingBytes + queuedBytes;

    return outputBytes === 0 || outputBytes + batchSize + (this.delivery?.pendingBytes ?? 0) <= MAX_BUFFERED_BYTES;
  }

  /**
   * A manual strategy can block a reservation indefinitely. A batch that needs the empty-output exception can't reserve
   * capacity until the ordered output and the driver are empty, so that other writers get a turn.
   */
  getReservationLimit(queuedBytes: number): number {
    const bytes = this.delivery?.pendingBytes ?? 0;

    return bytes === 0 || (this.isEmpty && queuedBytes === 0) ? Infinity : MAX_BUFFERED_BYTES - bytes;
  }

  begin(route: Route, bundle: Bundle, minor: number, maxFrame: number, queuedBytes: number): FrameEncoder {
    if (!this.hasCapacity(queuedBytes)) throw ChannelError.reject(ErrorCode.Overload);

    return this.#openFrame(route, bundle, minor, maxFrame);
  }

  /** Begins a frame whose capacity was decided before, as for each slice of a relayed batch. */
  beginAfterCapacityCheck(route: Route, bundle: Bundle, minor: number, maxFrame = NO_LIMIT): FrameEncoder {
    if (this.isEncoding) throw ChannelError.reject(ErrorCode.Overload);

    return this.#openFrame(route, bundle, minor, maxFrame);
  }

  #openFrame(route: Route, bundle: Bundle, minor: number, maxFrame: number): FrameEncoder {
    const peerKey = Route.getPeerKey(route);
    const outbox = this.#currentOutbox?.peerKey === peerKey ? this.#currentOutbox : this.#resolveOutbox(peerKey);

    this.#currentOutbox = outbox;
    this.#currentRoute = route;
    this.#currentBundle = Bundle.getId(bundle);
    this.#frameStart = outbox.frames.size;
    this.#maxFrameLength = maxFrame;

    const encoder = outbox.encoder;

    encoder.minor = minor;
    encoder.lastFrameStart = undefined;

    return encoder;
  }

  commitFrame(): boolean {
    const route = this.#currentRoute;

    if (route === undefined) return false;
    this.#currentRoute = undefined;

    const outbox = this.#currentOutbox!;
    const frames = outbox.frames;
    const start = this.#frameStart;
    const frameLength = frames.size - start;

    if (frameLength > this.#maxFrameLength) {
      frames.truncate(start);
      throw ChannelError.reject(ErrorCode.Overload);
    }

    const lastFrameStart = outbox.encoder.lastFrameStart;

    if (lastFrameStart === undefined || lastFrameStart < start || frameLength <= 0) {
      frames.truncate(start);

      return false;
    }

    this.#markReady(outbox);
    outbox.append(route, this.#currentBundle, frames.size, lastFrameStart);
    this.#pendingBytes += frameLength;

    return true;
  }

  discardFrame(): void {
    if (this.#currentRoute === undefined) return;
    this.#currentRoute = undefined;
    this.#currentOutbox!.frames.truncate(this.#frameStart);
  }

  /** Lets a delivery strategy choose the frames of the next batch. Returns false if it's the turn of ordered frames. */
  flushDelivery(send: SendBatch, getCapacity: GetRecordCapacity = () => undefined, isDeferred = false): boolean {
    const { delivery } = this;

    if (this.#deferredRecord !== undefined || !delivery?.isReady || (this.#preferOrdered && !this.isEmpty))
      return false;

    const capacity = getCapacity();
    const outbox = this.#selectDelivery(delivery, isDeferred);

    // The driver or the strategy can end the transport, which clears the outboxes.
    if (outbox === undefined || !this.#isCurrent(outbox)) return false;
    this.#preferOrdered = true;
    if (this.#planner.planRoute(outbox) === RoutePlan.Direct) this.#sendOutboxInPlace(outbox, send, capacity, true);
    else this.#sendBatch([outbox], send, capacity, true);

    if (!outbox.isEmpty) this.#markReady(outbox);
    if (outbox.isReady && outbox.isEmpty) {
      outbox.isReady = false;
      this.#readyOutboxes.splice(this.#readyOutboxes.indexOf(outbox), 1);
    }

    return true;
  }

  #selectDelivery(delivery: DeliveryRegistry, isDeferred: boolean): Outbox | undefined {
    let outbox: Outbox | undefined;

    try {
      delivery.select(
        this.#planner.targetBytes,
        {
          getProgress: (peer) => this.#outboxes.get(peer)?.progress,
          append: (route, bundle, frame) => {
            const isFirst = outbox === undefined;

            outbox ??= this.#resolveOutbox(Route.getPeerKey(route));
            outbox.appendDelivery(route, Bundle.getId(bundle), frame, isFirst);
            this.#pendingBytes += frame.length;
          }
        },
        isDeferred
      );
    } catch (error) {
      this.#preferOrdered = true;
      if (outbox !== undefined && this.#isCurrent(outbox)) this.#queueSelection(outbox);
      throw error;
    }

    return outbox;
  }

  /** The next ordered flush sends the frames accepted before the exception. */
  #queueSelection(outbox: Outbox): void {
    // Planning excludes the outbox from an unfinished pass, whose groups don't account for the new front run.
    this.#planner.planRoute(outbox);
    this.#planner.slices.length = 0;
    this.#markReady(outbox);
  }

  #isCurrent(outbox: Outbox): boolean {
    return this.#outboxes.get(outbox.peerKey) === outbox;
  }

  /** Sends the deferred record alone if there is one. The next flush continues with the frames after it. */
  flush(
    send: SendBatch,
    isWritable: () => boolean = () => true,
    getCapacity: GetRecordCapacity = () => undefined
  ): void {
    const ready = this.#readyOutboxes;

    if (ready.length === 0) return;

    if (this.#deferredRecord !== undefined) {
      this.#sendDeferredRecord(this.#deferredRecord, send, getCapacity());
    } else if (ready.length === 1 && this.#planner.canWriteDirectly(ready[0]!)) {
      this.#preferOrdered = false;
      this.#sendOutboxInPlace(ready[0]!, send, getCapacity(), false);
    } else {
      this.#planner.startPass(ready);
      while (isWritable()) {
        const capacity = getCapacity();
        const group = this.#planner.planNext(ready);

        if (group === undefined) break;
        this.#preferOrdered = false;
        if (!this.#sendBatch(group, send, capacity, false)) break;
        this.#planner.advance(group);
      }

      if (this.#pendingBytes === 0) this.#planner.endPass();
    }

    let retainedLength = 0;

    for (const outbox of ready) {
      outbox.isReady = !outbox.isEmpty;
      if (!outbox.isReady) continue;
      ready[retainedLength++] = outbox;
    }

    ready.length = retainedLength;
    this.#flushByteThreshold = this.#planner.getFlushThreshold(this.#pendingBytes);
  }

  clear(): void {
    const delivery = this.delivery;

    this.delivery = undefined;
    this.#deferredRecord = undefined;
    this.#planner.endPass();
    this.#planner.slices.length = 0;
    this.#currentOutbox = undefined;
    this.#currentRoute = undefined;
    this.#outboxes.clear();
    this.#readyOutboxes.length = 0;
    this.#pendingBytes = 0;
    this.#flushByteThreshold = this.#planner.targetBytes;
    this.#encoding.clear();
    delivery?.clear();
  }

  /** Lets the next batch reuse the route's alias. */
  release(route: Route): void {
    this.#encoding.aliases.release(route);
  }

  #markReady(outbox: Outbox): void {
    if (outbox.isReady) return;
    outbox.isReady = true;
    this.#readyOutboxes.push(outbox);
  }

  #resolveOutbox(peerKey: number): Outbox {
    let outbox = this.#outboxes.get(peerKey);

    if (outbox === undefined) {
      outbox = new Outbox(peerKey);
      this.#outboxes.set(peerKey, outbox);
    }

    return outbox;
  }

  #sendDeferredRecord(record: DeferredRecord, send: SendBatch, capacity: RecordCapacity | undefined): void {
    const { outboxes, isDelivery } = record;

    this.#deferredRecord = undefined;
    if (!this.#sendBatch(outboxes, send, capacity, isDelivery)) return;
    if (!isDelivery) this.#planner.advance(outboxes);
    if (this.#pendingBytes !== 0) return;
    this.#planner.endPass();
  }

  /** Returns false if the record has to wait for the driver. */
  #sendBatch(
    outboxes: readonly Outbox[],
    send: SendBatch,
    capacity: RecordCapacity | undefined,
    isDelivery: boolean
  ): boolean {
    const { slices } = this.#planner;
    const batch = this.#encoding.encodeSlices(slices);

    if (Egress.#requiresWait(batch, capacity)) {
      this.#deferRecord(outboxes, isDelivery);

      return false;
    }

    for (let index = 0; index < slices.length; index++) {
      const slice = slices[index]!;

      this.#pendingBytes -= slice.end - slice.start;
      if (slice.fragment === undefined) slice.outbox.advanceSendPosition(slice.end);
      else slice.outbox.recordSentPiece(slice.end, slice.fragment.endsInput);
    }

    slices.length = 0;
    for (let index = 0; index < outboxes.length; index++) outboxes[index]!.compact();
    this.#encoding.aliases.commit();
    send(batch);

    return true;
  }

  #sendOutboxInPlace(outbox: Outbox, send: SendBatch, capacity: RecordCapacity | undefined, isDelivery: boolean): void {
    const run = outbox.frontRun!;
    const batch = this.#encoding.encodeRun(outbox, run);

    if (Egress.#requiresWait(batch, capacity)) {
      const { route, end, lastFrameStart } = run;

      this.#planner.slices.push({ outbox, route, start: outbox.unsentStart, end, lastFrameStart });
      this.#deferRecord([outbox], isDelivery);

      return;
    }

    this.#pendingBytes -= run.end - outbox.unsentStart;
    outbox.advanceSendPosition(run.end);
    outbox.compact();
    this.#encoding.aliases.commit();
    send(batch);
  }

  #deferRecord(outboxes: readonly Outbox[], isDelivery: boolean): void {
    this.#encoding.aliases.rollBack();
    this.#deferredRecord = { outboxes, isDelivery };
  }

  /** A record over the limit never fits, so it goes to `submit`, which rejects it with `Overload`. */
  static #requiresWait(batch: Uint8Array, capacity: RecordCapacity | undefined): boolean {
    return capacity !== undefined && batch.length > capacity.available && batch.length <= capacity.limit;
  }
}
