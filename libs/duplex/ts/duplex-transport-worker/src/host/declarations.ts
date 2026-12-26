import { Cleanup } from '../cleanup.js';
import type { ErrorCode } from '@typeport/duplex-core';
import { PortOwnership } from '../port/ownership.js';
import type { PortDeclaration } from './options.js';

const MAX_CHANNEL_ID = 0xffff_ffff;

/** The channel at each index belongs to the port at the same index. */
export class PortDeclarations {
  readonly #declarations: readonly PortDeclaration[];

  constructor(declarations: readonly PortDeclaration[]) {
    this.#declarations = declarations.map(({ channelId, port, owner }) => ({ channelId, port, owner }));

    const channelIds = new Set<number>();
    const ports = new Set<MessagePort>();

    for (const { channelId, port } of this.#declarations) {
      if (!Number.isInteger(channelId) || channelId < 0 || channelId > MAX_CHANNEL_ID)
        throw new RangeError(`channelId must be an unsigned 32-bit integer, got ${channelId}`);
      if (channelIds.has(channelId)) throw new TypeError(`the channel ${channelId} has more than one port`);
      if (ports.has(port)) throw new TypeError(`the port of the channel ${channelId} is declared twice`);
      this.#validateOwnership(port, channelId);
      channelIds.add(channelId);
      ports.add(port);
    }
  }

  get channelIds(): Uint32Array {
    return Uint32Array.from(this.#declarations, ({ channelId }) => channelId);
  }

  get ports(): MessagePort[] {
    // A channel factory can claim a declared port between validation and transfer.
    return this.#declarations.map(({ port, channelId }) => {
      this.#validateOwnership(port, channelId);

      return port;
    });
  }

  #validateOwnership(port: MessagePort, channelId: number): void {
    if (PortOwnership.hasOwner(port))
      throw new TypeError(`the port of the channel ${channelId} already has an active transport`);
  }

  closeOwners(cleanup: Cleanup, reason: ErrorCode): void {
    for (const { owner } of this.#declarations) cleanup.run(() => owner?.close(reason));
  }

  /** A port without an owner stays with the caller. */
  closeOwnedPorts(cleanup: Cleanup): void {
    for (const { owner, port } of this.#declarations) {
      if (owner === undefined) continue;
      cleanup.run(() => port.close());
    }
  }
}
