import { BinaryWriter } from '@typeport/typecast-binary';

import { FrameKind } from '@typeport/duplex-core/wire';
import { FrameReader, type Frame, type FragmentMark, type InboundSlice } from '@typeport/duplex-transport/endpoint';
import type { TransportObserver } from '@typeport/duplex-transport/observation';
import { CORE } from '@typeport/duplex-core';

import type { Connection } from '../connection/lifecycle.js';
import type { RemoteClose } from './close.js';
import type { FrameDispatcher } from './dispatcher.js';
import type { FragmentReceiver, FrameSource } from './fragments.js';
import type { FrameLimits } from './limits.js';

export class SliceReceiver implements FrameSource {
  readonly #connection: Connection;
  readonly #limits: FrameLimits;
  readonly #fragments: FragmentReceiver;
  readonly #remoteClose: RemoteClose;
  readonly #dispatcher: FrameDispatcher;
  readonly #metrics: Pick<TransportObserver, 'recordMalformedSlice'> | undefined;

  constructor(
    connection: Connection,
    limits: FrameLimits,
    fragments: FragmentReceiver,
    remoteClose: RemoteClose,
    dispatcher: FrameDispatcher,
    metrics?: Pick<TransportObserver, 'recordMalformedSlice'>
  ) {
    this.#connection = connection;
    this.#limits = limits;
    this.#fragments = fragments;
    this.#remoteClose = remoteClose;
    this.#dispatcher = dispatcher;
    this.#metrics = metrics;
  }

  receive({ batch, slice, connection, core }: InboundSlice): boolean {
    return this.readFrames(batch, slice.start, slice.end, connection, core);
  }

  readFrames(
    batch: Uint8Array,
    start: number,
    end: number,
    connection: number | undefined,
    core: number,
    mark?: FragmentMark
  ): boolean {
    const initialSession = this.#connection.session;
    const frameReader = new FrameReader(batch, start, end);

    frameReader.batchCore = core;

    // The assembler copies fragments immediately. For other frames, a queued reader
    // or a custom payload codec can retain a slice, so the batch can't be reused.
    let fragmentsOnly = true;

    for (;;) {
      const session = this.#connection.session;

      // The remaining frames belong to a session that ended, even if its successor has the same connection ID.
      if (connection !== undefined && session !== initialSession) return false;
      frameReader.coreMinor = session?.core.minor ?? BinaryWriter.NEWEST_MINOR;
      frameReader.protocolMinor = session?.minor ?? BinaryWriter.NEWEST_MINOR;

      let frame: Frame | undefined;

      try {
        frame = frameReader.readNext();
      } catch {
        this.#metrics?.recordMalformedSlice();

        return false;
      }

      if (frame === undefined) return fragmentsOnly;
      try {
        if (frame.kind === FrameKind.Fragment) this.#receiveFragment(connection, core, frame.bytes, frame.isLastPiece);
        else {
          fragmentsOnly = false;
          this.#receiveFrame(connection, core, frame, frameReader.lastFrameLength, mark);
        }
      } catch {
        return false;
      }

      frameReader.skipFrame();
    }
  }

  #receiveFragment(connection: number | undefined, core: number, bytes: Uint8Array, isLastPiece: boolean): void {
    if (this.#remoteClose.isPending && connection !== undefined) return;
    this.#fragments.receive(connection, core, bytes, isLastPiece, this);
  }

  #receiveFrame(
    connection: number | undefined,
    core: number,
    frame: Frame,
    length: number,
    mark: FragmentMark | undefined
  ): void {
    const isCurrentCore = core === CORE.major;

    if (isCurrentCore && !this.#limits.accepts(frame.kind, length))
      return this.#limits.refuse(connection, frame.kind, 'id' in frame ? frame.id : undefined);
    if (!isCurrentCore && !FrameReader.isStable(frame)) return;
    this.#dispatcher.dispatch(connection, frame, mark);
  }
}
