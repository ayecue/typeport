import { ChunkAssembler, ChunkOutcomeKind } from '@typeport/typecast-stream';

import { FrameKind } from '@typeport/duplex-core/wire';
import {
  FrameReader,
  type FrameHead,
  type FragmentMarkAccess,
  type FragmentMark
} from '@typeport/duplex-transport/endpoint';
import { CORE } from '@typeport/duplex-core';

import type { Connection } from '../connection/lifecycle.js';
import type { FrameLimits } from './limits.js';

export interface FrameSource {
  readFrames(
    batch: Uint8Array,
    start: number,
    end: number,
    connection: number | undefined,
    core: number,
    mark?: FragmentMark
  ): boolean;
}

/** Reassembles frames. An incomplete notification reserves its place among the transport's queued work. */
export class FragmentReceiver {
  readonly #marks: FragmentMarkAccess;
  readonly #connection: Connection;
  readonly #limits: FrameLimits;
  readonly #fragments = new ChunkAssembler();
  #handshakeFragments: ChunkAssembler | undefined;
  #mark: FragmentMark | undefined;

  constructor(marks: FragmentMarkAccess, connection: Connection, limits: FrameLimits) {
    this.#marks = marks;
    this.#connection = connection;
    this.#limits = limits;
  }

  receive(
    connection: number | undefined,
    core: number,
    bytes: Uint8Array,
    isLastPiece: boolean,
    source: FrameSource
  ): void {
    if (connection === undefined) return this.#receiveHandshake(core, bytes, isLastPiece, source);
    if (core !== CORE.major || connection !== this.#connection.activeId) return;

    let isNotification = false;
    let refusedHead: FrameHead | undefined;
    const outcome = this.#fragments.add(bytes, isLastPiece, (first) => {
      const head = FrameReader.readHead(first);

      if (head !== undefined && this.#limits.accepts(head.kind, head.length)) {
        isNotification = head.kind === FrameKind.Message && head.id === undefined;

        return head.length;
      }

      refusedHead = head;

      return undefined;
    });

    switch (outcome.kind) {
      case ChunkOutcomeKind.Incomplete:
        if (isNotification) this.#mark = this.#marks.reserveMark();

        return;
      case ChunkOutcomeKind.Refusal:
        this.#releaseMark();
        if (refusedHead !== undefined) this.#limits.refuse(connection, refusedHead.kind, refusedHead.id);

        return;
      case ChunkOutcomeKind.Complete:
        this.#readCompleteFrame(connection, core, outcome.bytes, source);
    }
  }

  clearData(): void {
    this.#fragments.clear();
    this.#releaseMark();
  }

  clear(): void {
    this.#handshakeFragments = undefined;
    this.clearData();
  }

  /** Reading can run user code that begins another notification, whose mark must stay. */
  #readCompleteFrame(connection: number, core: number, bytes: Uint8Array, source: FrameSource): void {
    const mark = this.#mark;

    this.#mark = undefined;
    try {
      source.readFrames(bytes, 0, bytes.length, connection, core, mark);
    } finally {
      if (mark !== undefined) this.#marks.releaseMark(mark);
    }
  }

  #releaseMark(): void {
    const mark = this.#mark;

    if (mark === undefined) return;
    this.#mark = undefined;
    this.#marks.releaseMark(mark);
  }

  #receiveHandshake(core: number, bytes: Uint8Array, isLastPiece: boolean, source: FrameSource): void {
    const fragments = (this.#handshakeFragments ??= new ChunkAssembler());
    const outcome = fragments.add(bytes, isLastPiece, (first) => {
      const head = FrameReader.readHead(first);

      return head !== undefined && FrameReader.isControl(head.kind) ? head.length : undefined;
    });

    if (outcome.kind !== ChunkOutcomeKind.Complete) return;
    source.readFrames(outcome.bytes, 0, outcome.bytes.length, undefined, core);
  }
}
