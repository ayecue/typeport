import {
  Bundle,
  MAX_BUFFERED_BYTES,
  type OrderedQueues,
  type OrderedStrategy,
  type OutboxGrant
} from '@typeport/duplex-strategy';
import { BatchStrategy } from '@typeport/duplex-strategy-batch';
import type { BinaryWriter } from '@typeport/typecast-binary';

import { ErrorCode } from '@typeport/duplex-core';
import type { RecordCapacity } from '../../driver/contract.js';
import { ChannelError } from '../../errors/channel.js';
import { NO_LIMIT, type FrameEncoder } from '../../frame/encoder.js';
import { StreamPack, type StreamItemKind } from '../../frame/packed.js';
import { Route } from '../../frame/route.js';
import type { DeliveryRegistry } from '../delivery/registry.js';
import { BatchEncoding } from './encoding.js';
import { Outbox } from './outbox.js';
import type { PlannedSlice } from './slice.js';
import { RangeSlicer } from './slicer.js';

export type SendBatch = (batch: Uint8Array) => void;
export type GetRecordCapacity = () => RecordCapacity | undefined;

interface DeferredRecord {
  readonly outboxes: readonly Outbox[];
  readonly isDelivery: boolean;
}

class OutboxQueueView implements OrderedQueues {
  readonly #outboxes: readonly Outbox[];

  constructor(outboxes: readonly Outbox[]) {
    this.#outboxes = outboxes;
  }

  get length(): number {
    return this.#outboxes.length;
  }

  getFrontBundle(outbox: number): number | undefined {
    return this.#outboxes[outbox]?.frontBundle;
  }

  getSingleBundle(outbox: number): number | undefined {
    return this.#outboxes[outbox]?.singleBundle;
  }

  visitBundles(outbox: number, visit: (bundle: number) => boolean): void {
    this.#outboxes[outbox]?.visitBundles(visit);
  }

  getPendingBytes(outbox: number): number {
    return this.#outboxes[outbox]?.pendingBytes ?? 0;
  }

  isFragmenting(outbox: number): boolean {
    return this.#outboxes[outbox]?.nextPieceStart !== undefined;
  }
}

export class Egress {
  readonly #outboxes = new Map<number, Outbox>();
  readonly #indexedOutboxes: Outbox[] = [];
  readonly #queueView = new OutboxQueueView(this.#indexedOutboxes);
  readonly #readyOutboxes: Outbox[] = [];
  readonly #readyIndices: number[] = [];
  readonly #grants: OutboxGrant[] = [];
  readonly #slices: PlannedSlice[] = [];
  readonly #touched: Outbox[] = [];
  readonly #encoding = new BatchEncoding();
  readonly #strategy: OrderedStrategy;
  readonly #isDefaultBatch: boolean;
  #pendingBytes = 0;
  #preferOrdered = false;
  #emittedInPass = false;
  #hasStagedStream = false;
  /**
   * A planned record that waits for the driver. The slices refer to its unsent ranges, so a later write can
   * extend a run without enlarging the record.
   */
  #deferredRecord: DeferredRecord | undefined;
  #flushByteThreshold: number;
  #currentOutbox: Outbox | undefined;
  #currentRoute: Route | undefined;
  #currentBundle: number = Bundle.getId(Bundle.COMMON);
  #frameStart = 0;
  #maxFrameLength = NO_LIMIT;
  delivery: DeliveryRegistry | undefined;

  constructor(strategy: OrderedStrategy = new BatchStrategy()) {
    this.#strategy = strategy;
    this.#isDefaultBatch = strategy instanceof BatchStrategy;
    this.#flushByteThreshold = Math.max(1, strategy.getFlushThreshold(0));
  }

  get #targetBytes(): number {
    return Math.max(1, this.#strategy.targetBytes);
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

  commitStreamItem(
    itemKind: StreamItemKind,
    id: number,
    source: BinaryWriter | undefined,
    bodyLength: number,
    bytes?: Uint8Array
  ): boolean {
    const route = this.#currentRoute;

    if (route === undefined) return false;
    this.#currentRoute = undefined;

    if (StreamPack.getSingleFrameLength(id, bodyLength) > this.#maxFrameLength)
      throw ChannelError.reject(ErrorCode.Overload);

    const outbox = this.#currentOutbox!;
    const delta = outbox.appendStreamItem(
      route,
      this.#currentBundle,
      this.#maxFrameLength,
      itemKind,
      id,
      source,
      bodyLength,
      bytes
    );

    this.#markReady(outbox);
    this.#pendingBytes += delta;
    if (outbox.hasStagedStream) this.#hasStagedStream = true;

    return true;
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
    if (this.#hasStagedStream && outbox.hasStagedStream) {
      const end = frames.size;
      const flushedDelta = outbox.flushStream();

      if (flushedDelta !== 0) this.#pendingBytes += flushedDelta;

      const streamLength = frames.size - end;

      if (streamLength > 0) {
        const bytes = frames.getBytes();
        const streamRun = outbox.runs[outbox.runs.length - 1]!;

        // StreamBuffer wrote after `start..end`; place the staged stream ahead of the new frame.
        const temp = bytes.slice(end, end + streamLength);

        bytes.copyWithin(start + streamLength, start, end);
        bytes.set(temp, start);
        streamRun.end = start + streamLength;
        streamRun.lastFrameStart = start;
        outbox.append(route, this.#currentBundle, frames.size, lastFrameStart + streamLength);
        this.#pendingBytes += frameLength;

        return true;
      }
    }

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
    this.#strategy.exclude(outbox.index);
    if (this.#canWriteDirectly(outbox, this.#targetBytes)) this.#sendOutboxInPlace(outbox, send, capacity, true);
    else {
      RangeSlicer.planDeliveryRoute(outbox, this.#targetBytes, this.#slices);
      this.#sendBatch([outbox], send, capacity, true);
    }

    if (!outbox.isEmpty) this.#markReady(outbox);
    if (outbox.isReady && outbox.isEmpty) {
      outbox.isReady = false;
      this.#readyOutboxes.splice(this.#readyOutboxes.indexOf(outbox), 1);
    }

    return true;
  }

  #selectDelivery(delivery: DeliveryRegistry, isDeferred: boolean): Outbox | undefined {
    let outbox: Outbox | undefined;

    this.#flushReadyStreams();
    try {
      delivery.select(
        this.#targetBytes,
        {
          getProgress: (peer) => this.#outboxes.get(peer)?.progress,
          append: (route, bundle, frame) => {
            const isFirst = outbox === undefined;

            outbox ??= this.#resolveOutbox(Route.getPeerKey(route));
            this.#flushStream(outbox);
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
    this.#strategy.exclude(outbox.index);
    this.#slices.length = 0;
    this.#markReady(outbox);
  }

  #isCurrent(outbox: Outbox): boolean {
    return this.#outboxes.get(outbox.peerKey) === outbox;
  }

  #canWriteDirectly(outbox: Outbox, budget: number): boolean {
    const run = outbox.frontRun;

    return (
      run !== undefined &&
      outbox.firstRunIndex + 1 === outbox.runs.length &&
      run.end - outbox.unsentStart <= budget &&
      outbox.nextPieceStart === undefined
    );
  }

  /** Sends the deferred record alone if there is one. The next flush continues with the frames after it. */
  flush(
    send: SendBatch,
    isWritable: () => boolean = () => true,
    getCapacity: GetRecordCapacity = () => undefined
  ): void {
    const ready = this.#readyOutboxes;

    if (ready.length === 0) return;
    this.#flushReadyStreams();

    if (this.#deferredRecord !== undefined) {
      this.#sendDeferredRecord(this.#deferredRecord, send, getCapacity());
    } else if (this.#isDefaultBatch && ready.length === 1 && this.#canWriteDirectly(ready[0]!, this.#targetBytes)) {
      if (isWritable()) {
        this.#preferOrdered = false;
        this.#sendOutboxInPlace(ready[0]!, send, getCapacity(), false);
      }
    } else {
      this.#flushPlanned(ready, send, isWritable, getCapacity);
    }

    let retainedLength = 0;

    for (const outbox of ready) {
      outbox.isReady = !outbox.isEmpty;
      if (!outbox.isReady) continue;
      ready[retainedLength++] = outbox;
    }

    ready.length = retainedLength;
    this.#flushByteThreshold = Math.max(1, this.#strategy.getFlushThreshold(this.#pendingBytes));
  }

  #flushPlanned(
    ready: readonly Outbox[],
    send: SendBatch,
    isWritable: () => boolean,
    getCapacity: GetRecordCapacity
  ): void {
    this.#readyIndices.length = ready.length;
    for (let index = 0; index < ready.length; index++) this.#readyIndices[index] = ready[index]!.index;
    this.#emittedInPass = false;
    this.#strategy.begin(this.#readyIndices, this.#queueView);

    while (isWritable()) {
      const capacity = getCapacity();
      const group = this.#planNextGroup();

      if (group === undefined) break;
      this.#preferOrdered = false;
      if (this.#trySendFastPath(group, send, capacity)) {
        this.#emittedInPass = true;
        this.#strategy.commit(this.#queueView);
        continue;
      }

      if (!this.#sendBatch(group, send, capacity, false)) break;
      this.#emittedInPass = true;
      this.#strategy.commit(this.#queueView);
    }

    if (this.#pendingBytes !== 0) return;
    this.#strategy.reset();
  }

  #planNextGroup(): readonly Outbox[] | undefined {
    const hasMore = this.#strategy.plan(this.#queueView, this.#grants);

    if (hasMore) RangeSlicer.planGrants(this.#indexedOutboxes, this.#grants, this.#slices, this.#touched);
    else {
      this.#slices.length = 0;
      this.#touched.length = 0;
    }

    if (this.#slices.length > 0) return this.#touched;
    if (this.#emittedInPass) return undefined;

    const fallback = this.#readyOutboxes.find((outbox) => !outbox.isEmpty);

    if (fallback === undefined) return undefined;
    RangeSlicer.planDeliveryRoute(fallback, this.#targetBytes, this.#slices);

    return this.#slices.length > 0 ? [fallback] : undefined;
  }

  #trySendFastPath(group: readonly Outbox[], send: SendBatch, capacity: RecordCapacity | undefined): boolean {
    if (group.length !== 1 || this.#slices.length !== 1) return false;

    const slice = this.#slices[0]!;
    const outbox = group[0]!;
    const run = outbox.frontRun;

    if (
      slice.fragment !== undefined ||
      run === undefined ||
      slice.start !== outbox.unsentStart ||
      slice.end !== run.end ||
      outbox.firstRunIndex + 1 !== outbox.runs.length
    )
      return false;

    this.#slices.length = 0;
    this.#sendOutboxInPlace(outbox, send, capacity, false);

    return this.#deferredRecord === undefined;
  }

  clear(): void {
    const delivery = this.delivery;

    this.delivery = undefined;
    this.#deferredRecord = undefined;
    this.#strategy.reset();
    this.#grants.length = 0;
    this.#slices.length = 0;
    this.#touched.length = 0;
    this.#readyIndices.length = 0;
    this.#currentOutbox = undefined;
    this.#currentRoute = undefined;
    this.#outboxes.clear();
    this.#indexedOutboxes.length = 0;
    this.#readyOutboxes.length = 0;
    this.#pendingBytes = 0;
    this.#emittedInPass = false;
    this.#hasStagedStream = false;
    this.#flushByteThreshold = Math.max(1, this.#strategy.getFlushThreshold(0));
    this.#encoding.clear();
    delivery?.clear();
  }

  /** Lets the next batch reuse the route's alias. */
  release(route: Route): void {
    this.#encoding.aliases.release(route);
  }

  #flushStream(outbox: Outbox): void {
    const delta = outbox.flushStream();

    if (delta === 0) return;
    this.#pendingBytes += delta;
  }

  #flushReadyStreams(): void {
    if (!this.#hasStagedStream) return;

    const ready = this.#readyOutboxes;

    for (let index = 0; index < ready.length; index++) this.#flushStream(ready[index]!);
    this.#hasStagedStream = false;
  }

  #markReady(outbox: Outbox): void {
    if (outbox.isReady) return;
    outbox.isReady = true;
    this.#readyOutboxes.push(outbox);
  }

  #resolveOutbox(peerKey: number): Outbox {
    let outbox = this.#outboxes.get(peerKey);

    if (outbox === undefined) {
      outbox = new Outbox(peerKey, this.#indexedOutboxes.length);
      this.#outboxes.set(peerKey, outbox);
      this.#indexedOutboxes.push(outbox);
    }

    return outbox;
  }

  #sendDeferredRecord(record: DeferredRecord, send: SendBatch, capacity: RecordCapacity | undefined): void {
    const { outboxes, isDelivery } = record;

    this.#deferredRecord = undefined;
    if (!this.#sendBatch(outboxes, send, capacity, isDelivery)) return;
    if (!isDelivery) this.#strategy.commit(this.#queueView);
    if (this.#pendingBytes !== 0) return;
    this.#strategy.reset();
  }

  /** Returns false if the record has to wait for the driver. */
  #sendBatch(
    outboxes: readonly Outbox[],
    send: SendBatch,
    capacity: RecordCapacity | undefined,
    isDelivery: boolean
  ): boolean {
    const slices = this.#slices;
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

      this.#slices.push({ outbox, route, start: outbox.unsentStart, end, lastFrameStart });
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
    this.#deferredRecord = { outboxes: [...outboxes], isDelivery };
  }

  /** A record over the limit never fits, so it goes to `submit`, which rejects it with `Overload`. */
  static #requiresWait(batch: Uint8Array, capacity: RecordCapacity | undefined): boolean {
    return capacity !== undefined && batch.length > capacity.available && batch.length <= capacity.limit;
  }
}
