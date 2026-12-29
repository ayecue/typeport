import { Role } from '@typeport/duplex-core';
import { BatchReader, type Slice } from '../frame/batch/reader.js';
import type { TransportObserver } from '../monitoring/transport.js';
import type { Endpoint, EndpointTable, InboundSlice } from '../endpoint/table.js';
import { InboundAliasTable } from './aliases.js';

/** Passes the slices of a batch to their endpoints. */
export class BatchRouter {
  readonly #endpoints: EndpointTable;
  readonly #isEnded: () => boolean;
  readonly #metrics: TransportObserver | undefined;
  readonly #aliases = new InboundAliasTable();

  constructor(endpoints: EndpointTable, isEnded: () => boolean = () => false, metrics?: TransportObserver) {
    this.#endpoints = endpoints;
    this.#isEnded = isEnded;
    this.#metrics = metrics;
  }

  /** Returns true if the batch can be reused immediately. */
  routeBatch(bytes: Uint8Array, isReusable: boolean): boolean {
    const batch = BatchReader.read(bytes);

    if (batch === undefined) {
      this.#metrics?.recordInvalidBatch();

      return false;
    }

    let canReuse = isReusable;
    let groups: Map<Endpoint, InboundSlice[]> | undefined;

    for (;;) {
      if (this.#isEnded()) return false;

      let slice: Slice | undefined;

      try {
        slice = batch.readNext();
      } catch {
        this.#metrics?.recordInvalidBatch();
        canReuse = false;
        break;
      }

      if (slice === undefined) break;

      const route = this.#aliases.getRoute(slice.key);

      if (route === undefined) {
        this.#metrics?.recordUnroutedSlice();
        continue;
      }

      const localRole = route.from === Role.Client ? Role.Provider : Role.Client;
      const endpoint = this.#endpoints.find(route.channel, localRole);

      if (endpoint === undefined) {
        this.#metrics?.recordUnroutedSlice();
        continue;
      }

      const inbound = { batch: bytes, slice, connection: route.connection, core: batch.core };

      if (endpoint.receiveSlices !== undefined) {
        groups ??= new Map();

        const group = groups.get(endpoint);

        if (group === undefined) groups.set(endpoint, [inbound]);
        else group.push(inbound);
      } else if (canReuse && endpoint.receiveReusable !== undefined)
        canReuse = endpoint.receiveReusable(inbound) === true;
      else {
        canReuse = false;
        endpoint.receive(inbound);
      }
    }

    if (groups !== undefined) this.#deliverGroups(groups);

    return canReuse;
  }

  clear(): void {
    this.#aliases.clear();
  }

  #deliverGroups(groups: Map<Endpoint, InboundSlice[]>): void {
    for (const [endpoint, group] of groups) {
      if (this.#isEnded()) return;
      endpoint.receiveSlices!(group);
    }
  }
}
