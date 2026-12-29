import { BinaryWriter } from '@typeport/typecast-binary';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Role } from '@typeport/duplex-core';
import { ChannelError } from '../../errors/channel.js';
import { FrameEncoder } from '../../frame/encoder.js';
import type { StreamItemKind } from '../../frame/packed.js';
import { FrameReader, getShortFrameEnd } from '../../frame/reader.js';
import type { CommitListener, TransportWriter } from '../../output/writer.js';

export interface WritePermit {
  readonly encoder: FrameEncoder;
  commit(isStream?: boolean, listener?: CommitListener): void;
  commitWith(transition: () => void): boolean;
  discard(): void;
}

/** Egress admits one write at a time. A stale permit must never release its replacement. */
export class PermitSlot {
  #current: BinaryWriter | undefined;
  readonly #role: Role;
  readonly writer: TransportWriter;

  constructor(role: Role, writer: TransportWriter) {
    this.#role = role;
    this.writer = writer;
  }

  begin(target: FrameEncoder): WritePermit {
    const source = this.#begin(target);

    return new FramePermit(this, target, source);
  }

  /** The private writer identifies the write even if the codec detaches and replaces this endpoint. */
  #begin(target: FrameEncoder): BinaryWriter {
    const source = new BinaryWriter(64);

    source.minor = target.minor;
    this.#current = source;

    return source;
  }

  writeSegment(target: FrameEncoder, encode: (source: BinaryWriter) => boolean, verify?: () => void): void {
    const source = this.#begin(target);
    let isStream: boolean;

    try {
      isStream = encode(source);
      if (typeof isStream !== 'boolean') throw new TypeError('Expected synchronous segment encoding');
      this.publish(target, source, undefined, verify);
    } catch (error) {
      this.discard(source);
      throw error;
    }

    this.writer.commit(isStream);
  }

  writeStreamItem(
    target: FrameEncoder,
    itemKind: StreamItemKind,
    id: number,
    encodeBody: (source: BinaryWriter) => void,
    verify?: () => void
  ): void {
    const source = this.#begin(target);
    let size: number;
    let bytes: Uint8Array | undefined;

    try {
      encodeBody(source);
      this.#requireCurrent(source, verify);
      size = source.size;
      if (size > BinaryWriter.LOOP_COPY_LIMIT) bytes = source.getBytes();
      if (verify !== undefined) {
        verify();
        this.#requireCurrent(source);
      }

      this.#current = undefined;
    } catch (error) {
      this.discard(source);
      throw error;
    }

    this.writer.commitStreamItem(itemKind, id, source, size, bytes);
  }

  revoke(): void {
    if (this.#current === undefined) return;
    this.discard(this.#current);
  }

  discard(source: BinaryWriter): void {
    if (this.#current !== source) return;
    this.#current = undefined;
    this.writer.discard();
  }

  #requireCurrent(source: BinaryWriter, verify?: () => void): void {
    if (this.#current === source) return;
    // A disconnect can revoke the slot before the channel reports the session's end reason.
    verify?.();
    throw ChannelError.createUnavailable();
  }

  publish(target: FrameEncoder, source: BinaryWriter, encoder?: FrameEncoder, verify?: () => void): void {
    this.#requireCurrent(source, verify);

    // Synchronous segments always start in an empty writer. A permit can encode several frames.
    const start = encoder === undefined ? 0 : encoder.lastFrameStart;
    const size = source.size;
    // Creating a view may call a codec-supplied subarray method. Do it before the last ownership check.
    const shortEnd = size <= BinaryWriter.LOOP_COPY_LIMIT ? getShortFrameEnd(source) : undefined;
    const bytes = shortEnd === undefined ? source.getBytes() : undefined;
    const kind = bytes === undefined ? BinaryWriter.getByte(source, 0) : bytes[0];

    // Only the batch encoder may fragment frames or mark the last frame in a slice.
    if (kind === undefined || FrameKind[kind] === undefined || kind === FrameKind.Fragment)
      throw new TypeError('Expected an unfragmented endpoint frame');

    const end = bytes === undefined ? shortEnd : FrameReader.getEnd(bytes, 0);

    if (start !== 0 || end !== size || (bytes !== undefined && bytes.length !== size))
      throw new TypeError('A write requires exactly one complete frame');
    if (kind === FrameKind.Open && this.#role !== Role.Client) throw new TypeError('Only a client may send Open');
    if (
      (kind === FrameKind.Listen || kind === FrameKind.Ack || kind === FrameKind.Refuse) &&
      this.#role !== Role.Provider
    )
      throw new TypeError('Only a provider may send Listen, Ack or Refuse');

    this.#requireCurrent(source, verify);
    if (bytes === undefined) target.appendWrittenFrame(source, size);
    else target.appendFrame(bytes);
    // A codec's byte view can cancel the exchange without detaching the endpoint.
    if (verify !== undefined) {
      verify();
      this.#requireCurrent(source);
    }

    this.#current = undefined;
  }
}

/** A user codec can retain the writer it receives. Only a completed frame is copied into the outbox. */
class FramePermit implements WritePermit {
  readonly #bytes: BinaryWriter;
  readonly encoder: FrameEncoder;
  readonly #slot: PermitSlot;
  readonly #target: FrameEncoder;

  constructor(slot: PermitSlot, target: FrameEncoder, source: BinaryWriter) {
    this.#slot = slot;
    this.#target = target;
    this.#bytes = source;
    this.encoder = new FrameEncoder(source);
    Object.freeze(this);
  }

  commit(isStream = false, listener?: CommitListener): void {
    this.#publish();
    this.#slot.writer.commit(isStream, listener);
  }

  commitWith(transition: () => void): boolean {
    this.#publish();

    return this.#slot.writer.commitWith(transition);
  }

  discard(): void {
    this.#slot.discard(this.#bytes);
  }

  #publish(): void {
    try {
      this.#slot.publish(this.#target, this.#bytes, this.encoder);
    } catch (error) {
      this.discard();
      throw error;
    }
  }
}
