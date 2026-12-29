import { Bundle, type DeliveryStatus, type StrategyType } from '@typeport/duplex-strategy';
import type { BinaryWriter } from '@typeport/typecast-binary';
import { ErrorCode, type Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '../../errors/channel.js';
import type { FrameEncoder } from '../../frame/encoder.js';
import type { StreamItemKind } from '../../frame/packed.js';
import { FrameReader } from '../../frame/reader.js';
import type { Route } from '../../frame/route.js';
import type { TransportWriter } from '../../output/writer.js';
import { PermitSlot, type WritePermit } from './permit.js';

/** Only the connection ID can change during an endpoint's lifetime. */
export class EndpointWriter {
  readonly #channel: number;
  readonly #role: Role;
  readonly #writer: TransportWriter;
  readonly #isAttached: () => boolean;
  #route: Route | undefined;
  readonly #slot: PermitSlot;
  #ownsBuildSlot = false;

  constructor(channel: number, role: Role, writer: TransportWriter, isAttached: () => boolean) {
    this.#channel = channel;
    this.#role = role;
    this.#writer = writer;
    this.#slot = new PermitSlot(role, writer);
    this.#isAttached = isAttached;
  }

  #getRoute(connection: number | undefined): Route {
    const route = this.#route;

    if (route !== undefined && route.connection === connection) {
      if (!this.#isAttached()) throw ChannelError.createUnavailable();

      return route;
    }

    if (connection !== undefined && (!Number.isInteger(connection) || connection < 1 || connection > 0xffff_ffff))
      throw new RangeError('Expected a nonzero 32-bit connection ID');
    if (!this.#isAttached()) throw ChannelError.createUnavailable();
    this.#route = Object.freeze({ from: this.#role, channel: this.#channel, connection });

    return this.#route;
  }

  get hasCapacity(): boolean {
    return this.#isAttached() && this.#writer.hasCapacity && this.#isAttached();
  }

  hasWaitingWriters(): boolean {
    return this.#isAttached() && this.#writer.hasWaitingWriters() && this.#isAttached();
  }

  requestCapacity(): void {
    if (!this.#isAttached()) return;
    this.#writer.requestCapacity();
  }

  refreshCapacity(): void {
    if (!this.#isAttached()) return;
    this.#writer.refreshCapacity();
  }

  tryAcquireBuildSlot(): boolean {
    if (!this.#isAttached() || !this.#writer.tryAcquireBuildSlot()) return false;
    this.#ownsBuildSlot = true;
    if (this.#isAttached()) return true;
    this.releaseBuildSlot();

    return false;
  }

  releaseBuildSlot(): void {
    if (!this.#ownsBuildSlot) return;
    this.#ownsBuildSlot = false;
    this.#writer.releaseBuildSlot();
  }

  requestBuildSlot(): void {
    if (!this.#isAttached()) return;
    this.#writer.requestBuildSlot();
  }

  tryBegin(
    connection: number | undefined,
    bundle: Bundle,
    minor: number,
    maxFrame: number,
    resume = false
  ): WritePermit | undefined {
    const target = this.#tryBeginFrame(connection, bundle, minor, maxFrame, resume);

    return target === undefined ? undefined : this.#slot.begin(target);
  }

  /** Synchronously encode one segment. The callback reports whether to schedule a stream write. */
  tryWriteSegment(
    connection: number,
    bundle: Bundle,
    minor: number,
    maxFrame: number,
    encode: (source: BinaryWriter) => boolean,
    verify?: () => void
  ): boolean {
    const target = this.#tryBeginFrame(connection, bundle, minor, maxFrame, false);

    if (target === undefined) return false;
    this.#slot.writeSegment(target, encode, verify);

    return true;
  }

  /** Synchronously encode one packable stream item body, coalescing in place with the previous frame. */
  tryWriteStreamItem(
    connection: number,
    bundle: Bundle,
    minor: number,
    maxFrame: number,
    itemKind: StreamItemKind,
    id: number,
    encodeBody: (source: BinaryWriter) => void,
    verify?: () => void
  ): boolean {
    const target = this.#tryBeginFrame(connection, bundle, minor, maxFrame, false);

    if (target === undefined) return false;
    this.#slot.writeStreamItem(target, itemKind, id, encodeBody, verify);

    return true;
  }

  #tryBeginFrame(
    connection: number | undefined,
    bundle: Bundle,
    minor: number,
    maxFrame: number,
    resume: boolean
  ): FrameEncoder | undefined {
    const route = this.#getRoute(connection);

    // The common bundle needs no user property read between route lookup and the capacity probe.
    if (bundle !== Bundle.COMMON || resume) {
      if (bundle !== Bundle.COMMON) bundle = Bundle.createWithKey(Bundle.getId(bundle));
      if (resume && this.#writer.hasWaitingWriters(route)) return undefined;
      if (!this.#isAttached()) return undefined;
    }

    if (!this.#writer.hasCapacity || !this.#isAttached()) return undefined;

    return this.#writer.beginAfterCapacityCheck(route, bundle, minor, maxFrame);
  }

  begin(connection: number, bundle: Bundle, minor: number, maxFrame: number): WritePermit {
    const permit = this.tryBegin(connection, bundle, minor, maxFrame);

    if (permit === undefined) {
      if (!this.#isAttached()) throw ChannelError.createUnavailable();
      throw ChannelError.reject(ErrorCode.Overload);
    }

    return permit;
  }

  release(connection: number): void {
    if (!this.#isAttached()) return;
    this.#writer.release(this.#getRoute(connection));
  }

  bindDelivery<O>(connection: number, type: number, bundle: Bundle, strategy: StrategyType<O>, options: O): void {
    this.#writer.bindDelivery(this.#getRoute(connection), type, bundle, strategy, options);
  }

  getDeliveryLimit(connection: number, type: number, key: number): number {
    return this.#writer.getDeliveryLimit(this.#getRoute(connection), type, key);
  }

  submitDelivery(connection: number, type: number, key: number, frame: Uint8Array): DeliveryStatus {
    if (frame[0] !== FrameKind.Message || FrameReader.getEnd(frame, 0) !== frame.length)
      throw new TypeError('Expected a single delivery message');

    return this.#writer.submitDelivery(this.#getRoute(connection), type, key, frame);
  }

  invalidateDelivery(connection: number, type: number, key: number): boolean {
    return this.#writer.invalidateDelivery(this.#getRoute(connection), type, key);
  }

  flushDelivery(connection: number): void {
    this.#writer.flushDelivery(this.#getRoute(connection));
  }

  flushAll(): void {
    if (!this.#isAttached()) return;
    this.#writer.flushAll();
  }

  requestPromptFlush(): void {
    if (!this.#isAttached()) return;
    this.#writer.requestPromptFlush();
  }

  checkDrain(): void {
    if (!this.#isAttached()) return;
    this.#writer.checkDrain();
  }

  revoke(): void {
    this.releaseBuildSlot();
    this.#slot.revoke();
  }
}
