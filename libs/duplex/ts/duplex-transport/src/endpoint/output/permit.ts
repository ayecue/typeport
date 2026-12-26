import { BinaryWriter } from '@typeport/typecast-binary';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Role } from '@typeport/duplex-core';
import { ChannelError } from '../../errors/channel.js';
import { FrameEncoder } from '../../frame/encoder.js';
import { FrameReader } from '../../frame/reader.js';
import type { CommitListener, TransportWriter } from '../../output/writer.js';

export interface WritePermit {
  readonly encoder: FrameEncoder;
  commit(isStream?: boolean, listener?: CommitListener): void;
  commitWith(transition: () => void): boolean;
  discard(): void;
}

/** A user codec can retain the writer it receives. Only a completed frame is copied into the outbox. */
export class FramePermit implements WritePermit {
  readonly #bytes = new BinaryWriter(64);
  readonly encoder = new FrameEncoder(this.#bytes);
  readonly #role: Role;
  readonly #target: FrameEncoder;
  readonly #writer: TransportWriter;
  #release: (() => void) | undefined;

  constructor(role: Role, target: FrameEncoder, writer: TransportWriter, release: () => void) {
    this.#role = role;
    this.#target = target;
    this.#writer = writer;
    this.#release = release;
    this.encoder.minor = target.minor;
    Object.freeze(this);
  }

  commit(isStream = false, listener?: CommitListener): void {
    this.#publish();
    this.#writer.commit(isStream, listener);
  }

  commitWith(transition: () => void): boolean {
    this.#publish();

    return this.#writer.commitWith(transition);
  }

  discard(): void {
    if (this.#release === undefined) return;
    this.#finish();
    this.#writer.discard();
  }

  #finish(): void {
    const release = this.#release;

    if (release === undefined) throw ChannelError.createUnavailable();
    this.#release = undefined;
    release();
  }

  #publish(): void {
    if (this.#release === undefined) throw ChannelError.createUnavailable();
    try {
      const bytes = this.#bytes.getBytes();
      const kind = bytes[0];

      // Only the batch encoder may fragment frames or mark the last frame in a slice.
      if (kind === undefined || FrameKind[kind] === undefined || kind === FrameKind.Fragment)
        throw new TypeError('Expected an unfragmented endpoint frame');
      if (this.encoder.lastFrameStart !== 0 || FrameReader.getEnd(bytes, 0) !== bytes.length)
        throw new TypeError('A write requires exactly one complete frame');
      if (kind === FrameKind.Open && this.#role !== Role.Client) throw new TypeError('Only a client may send Open');
      if (
        (kind === FrameKind.Listen || kind === FrameKind.Ack || kind === FrameKind.Refuse) &&
        this.#role !== Role.Provider
      )
        throw new TypeError('Only a provider may send Listen, Ack or Refuse');
      if (this.#release === undefined) throw ChannelError.createUnavailable();
      this.#target.appendFrame(bytes);
      this.#finish();
    } catch (error) {
      this.discard();
      throw error;
    }
  }
}
