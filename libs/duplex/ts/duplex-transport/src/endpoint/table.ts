import { Role, type ErrorCode } from '@typeport/duplex-core';
import type { Slice } from '../frame/batch/reader.js';
import { Route } from '../frame/route.js';

export interface InboundSlice {
  readonly batch: Uint8Array;
  readonly slice: Slice;
  readonly connection: number | undefined;
  readonly core: number;
}

export interface Endpoint {
  activate?(): void;
  hasPendingStartup?(): boolean;
  receive(inbound: InboundSlice): void;
  receiveSlices?(slices: InboundSlice[]): void;
  resumeWrites?(): void;
  hasPendingOutput?(): boolean;
  /** After close, retain the route only until the early session's final Close can be written. */
  hasPendingClose?(): boolean;
  needsCapacity?(batchLimit?: number): boolean;
  hasPendingBuilder?(): boolean;
  resumeBuilder?(): boolean;
  /** Return true only if the batch can be reused immediately. */
  receiveReusable?(inbound: InboundSlice): boolean;
  hasPendingPeerClose?(): boolean;
  handleDisconnect(): void;
  close(reason: ErrorCode): void;
}

export interface EndpointReservation {
  publish(): void;
  reject(onStart: () => void): void;
  detach(): boolean;
}

export type EndpointLifetime = Pick<Endpoint, 'close' | 'handleDisconnect'>;

interface EndpointEntry {
  readonly endpoint: Endpoint;
  readonly lifetime: EndpointLifetime;
  routable: boolean;
  rejectOnStart?: () => void;
  active: boolean;
}

export class EndpointTable {
  readonly #endpoints = new Map<number, EndpointEntry>();

  get size(): number {
    return this.#endpoints.size;
  }

  get hasRoutes(): boolean {
    for (const entry of this.#endpoints.values()) if (entry.routable) return true;

    return false;
  }

  listEndpoints(): Endpoint[] {
    const endpoints: Endpoint[] = [];

    for (const entry of this.#endpoints.values()) if (entry.routable) endpoints.push(entry.endpoint);

    return endpoints;
  }

  /** Shutdown also owns reserved routes that never became eligible for input or writer turns. */
  listRegistrations(): readonly EndpointEntry[] {
    return [...this.#endpoints.values()];
  }

  find(channel: number, role: Role): Endpoint | undefined {
    const entry = this.#endpoints.get(channel * 2 + role);

    return entry?.routable ? entry.endpoint : undefined;
  }

  activate(endpoint: Endpoint, channel: number, role: Role): void {
    const entry = this.#endpoints.get(channel * 2 + role);

    if (entry?.endpoint !== endpoint) return;
    this.#activate(entry);
  }

  rejectPending(): void {
    for (const entry of this.#endpoints.values()) entry.rejectOnStart?.();
  }

  activateAll(): void {
    for (const entry of this.#endpoints.values()) this.#activate(entry);
  }

  #activate(entry: EndpointEntry): void {
    if (!entry.routable || entry.active) return;
    entry.active = true;
    entry.endpoint.activate?.();
  }

  needsCapacity(except?: Route, batchLimit?: number): boolean {
    const exceptKey = except === undefined ? undefined : Route.getPeerKey(except);

    for (const [key, { endpoint, routable }] of this.#endpoints) {
      if (!routable || key === exceptKey) continue;
      if ((endpoint.needsCapacity?.(batchLimit) ?? endpoint.hasPendingOutput?.()) || endpoint.hasPendingBuilder?.())
        return true;
    }

    return false;
  }

  reserve(channel: number, role: Role, endpoint: Endpoint, lifetime: EndpointLifetime): EndpointReservation {
    const peerKey = channel * 2 + role;

    if (this.#endpoints.has(peerKey))
      throw new TypeError(`the transport already has a ${Role[role]} of the channel ${channel}`);

    const entry: EndpointEntry = { endpoint, lifetime, routable: false, active: false };

    this.#endpoints.set(peerKey, entry);

    return {
      publish: () => {
        if (this.#endpoints.get(peerKey) !== entry || entry.rejectOnStart !== undefined) return;
        entry.routable = true;
      },
      reject: (onStart) => {
        if (this.#endpoints.get(peerKey) !== entry || entry.routable) return;
        entry.rejectOnStart = onStart;
      },
      detach: () => this.#endpoints.get(peerKey) === entry && this.#endpoints.delete(peerKey)
    };
  }
}
