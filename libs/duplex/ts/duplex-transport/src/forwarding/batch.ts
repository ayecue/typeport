import type { Bundle } from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Role } from '@typeport/duplex-core';
import { BatchReader, type Slice } from '../frame/batch/reader.js';
import { BatchWriter } from '../frame/batch/writer.js';
import { SliceKeyKind } from '../frame/key.js';
import { FrameReader } from '../frame/reader.js';
import type { Route } from '../frame/route.js';
import type { InboundSlice } from '../endpoint/table.js';
import type { InboundAliasTable } from '../input/aliases.js';
import type { TransportWriter } from '../output/writer.js';

export enum RelayActivityKind {
  Route,
  Ack,
  Close
}

export interface RelayActivity {
  readonly kind: RelayActivityKind;
  readonly connection: number;
}

interface RoutedSlice {
  readonly route: Route;
  readonly slice: Slice;
}

/** The port may retain or mutate its input, including during a capacity probe. */
export class ForwardBatch {
  readonly #bytes: Uint8Array;
  readonly #slices: RoutedSlice[] = [];
  readonly activity: RelayActivity[] = [];

  constructor(bytes: Uint8Array, channel: number, role: Role, aliases: InboundAliasTable) {
    if (!ArrayBuffer.isView(bytes) || !(bytes instanceof Uint8Array)) throw new TypeError('Expected a binary batch');
    this.#bytes = new Uint8Array(bytes);

    const batch = BatchReader.parse(this.#bytes);

    if (!batch.isCurrentMajor) return;

    // Validate the entire envelope before applying even the first alias announcement.
    const validator = BatchReader.parse(this.#bytes);

    while (validator.hasSlices) {
      const { start, end } = validator.readNext()!;
      const frames = new FrameReader(this.#bytes, start, end);

      while (frames.readNextRaw() !== undefined);
    }

    while (batch.hasSlices) {
      const slice = batch.readNext()!;
      const route = aliases.getRoute(slice.key);

      if (route?.channel !== channel || route.from !== role) continue;
      this.#slices.push({ route, slice });
      ForwardBatch.#readActivity(this.activity, role, route.connection, this.#bytes, slice);
    }
  }

  get size(): number {
    return this.#bytes.byteLength;
  }

  static encode(slices: InboundSlice[], channel: number, role: Role) {
    const from = role === Role.Client ? Role.Provider : Role.Client;
    const writer = new BatchWriter(new BinaryWriter(), slices[0]!.core, slices.length);
    const activity: RelayActivity[] = [];

    for (const { batch, slice, connection } of slices) {
      ForwardBatch.#readActivity(activity, from, connection, batch, slice);
      writer.writeRawSlice(
        { kind: SliceKeyKind.NoAlias, route: { from, channel, connection } },
        batch.subarray(slice.start, slice.end)
      );
    }

    return { bytes: writer.finish(), activity };
  }

  static #readActivity(
    events: RelayActivity[],
    from: Role,
    connection: number | undefined,
    bytes: Uint8Array,
    slice: Slice
  ): void {
    if (connection !== undefined) events.push({ kind: RelayActivityKind.Route, connection });

    const reader = new FrameReader(bytes, slice.start, slice.end);

    try {
      for (let frame = reader.readNextRaw(); frame !== undefined; frame = reader.readNextRaw()) {
        const id = from === Role.Provider ? reader.tryReadAckConnection(frame) : undefined;

        if (id !== undefined && id !== 0) events.push({ kind: RelayActivityKind.Ack, connection: id });
        else if (frame.kind === FrameKind.Close && connection !== undefined)
          events.push({ kind: RelayActivityKind.Close, connection });
      }
    } catch {
      // A network slice can end in a truncated frame. Defer its rejection to the receiving channel.
    }
  }

  write(writer: TransportWriter, bundle: Bundle): boolean {
    let committed = false;

    for (const { route, slice } of this.#slices) {
      const reader = new FrameReader(this.#bytes, slice.start, slice.end);
      const encoder = writer.beginForward(route, bundle);

      try {
        for (let frame = reader.readNextRaw(); frame !== undefined; frame = reader.readNextRaw())
          encoder.writeRawFrame(frame.kind, this.#bytes.subarray(frame.start, frame.end));
      } catch (error) {
        writer.discard();
        throw error;
      }

      committed = writer.commitForward() || committed;
    }

    return committed;
  }
}
