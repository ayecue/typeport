import { Role, type ErrorCode } from '../definition.generated.js';
import { BatchReader, type Slice } from '../frame/batch.js';
import { InboundAliasTable } from './aliases.js';

export interface InboundSlice {
  readonly batch: Uint8Array;
  readonly slice: Slice;
  readonly connection: number | undefined;
  readonly core: number;
}

export interface Endpoint {
  receive(inbound: InboundSlice): void;
  /** Receives the slice instead of `receive`. Return true to release all references to the batch. */
  receiveReusable?(inbound: InboundSlice): boolean;
  handleDisconnect(): void;
  close(reason: ErrorCode): void;
}

export class EndpointTable {
  readonly #endpoints = new Map<number, Endpoint>();
  readonly #aliases = new InboundAliasTable();

  get size(): number {
    return this.#endpoints.size;
  }

  toArray(): Endpoint[] {
    return [...this.#endpoints.values()];
  }

  attach(channel: number, role: Role, endpoint: Endpoint): () => boolean {
    const peerKey = channel * 2 + role;

    if (this.#endpoints.has(peerKey))
      throw new TypeError(`the transport already has a ${Role[role]} of the channel ${channel}`);
    this.#endpoints.set(peerKey, endpoint);

    return () => this.#endpoints.get(peerKey) === endpoint && this.#endpoints.delete(peerKey);
  }

  routeBatch(bytes: Uint8Array, reusable = false): boolean {
    const batch = BatchReader.read(bytes);

    if (batch === undefined) return false;

    const endpoints = this.#endpoints;
    let slice: Slice | undefined;

    for (;;) {
      try {
        slice = batch.readNext();
      } catch {
        return false;
      }

      if (slice === undefined) return reusable;

      const route = this.#aliases.getRoute(slice.key);

      if (route === undefined) continue;

      const localRole = route.from === Role.Client ? Role.Provider : Role.Client;
      const endpoint = endpoints.get(route.channel * 2 + localRole);

      if (endpoint === undefined) continue;

      const inbound = { batch: bytes, slice, connection: route.connection, core: batch.core };

      if (reusable && endpoint.receiveReusable !== undefined) reusable = endpoint.receiveReusable(inbound) === true;
      else {
        reusable = false;
        endpoint.receive(inbound);
      }
    }
  }

  clearAliases(): void {
    this.#aliases.clear();
  }
}
