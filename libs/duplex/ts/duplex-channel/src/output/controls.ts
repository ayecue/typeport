import { FrameKind } from '@typeport/duplex-core/wire';
import type { ErrorCode } from '@typeport/duplex-core';
import type { Control, CapacityAccess } from '@typeport/duplex-transport/endpoint';
import type { HandshakeControl } from '../endpoint/transition/control.js';

import type { ChannelOutput } from './frames.js';

/** Writes connection controls, and retries a handshake control or the final Close after an overload. */
export class ControlWriter {
  readonly #transport: CapacityAccess;
  readonly #output: ChannelOutput;
  #pendingHandshake: HandshakeControl | undefined;
  #pendingClose: { readonly connection: number; readonly reason: ErrorCode } | undefined;

  constructor(transport: CapacityAccess, output: ChannelOutput) {
    this.#transport = transport;
    this.#output = output;
  }

  get hasPendingHandshake(): boolean {
    return this.#pendingHandshake !== undefined;
  }

  get pendingHandshake(): HandshakeControl | undefined {
    return this.#pendingHandshake;
  }

  get hasPendingClose(): boolean {
    return this.#pendingClose !== undefined;
  }

  write(control: Control, connection: number | undefined, isFinal: boolean): void {
    if (control.kind === FrameKind.Open || control.kind === FrameKind.Listen || control.kind === FrameKind.Refuse) {
      const replacesHandshake = this.hasPendingHandshake;

      // The driver can deliver another Open for this ID while reporting capacity.
      this.#pendingHandshake = control;
      if (!this.resumeHandshake()) return this.#transport.requestCapacity();
      if (replacesHandshake) this.#transport.refreshCapacity();

      return;
    }

    if (control.kind === FrameKind.Close && connection !== undefined && isFinal) {
      this.#pendingClose = { connection, reason: control.reason };
      if (!this.resumeClose()) this.#transport.requestCapacity();

      return;
    }

    this.#output.writeControl(control, connection);
  }

  resumeHandshake(): boolean {
    const control = this.#pendingHandshake;

    if (control === undefined) return true;

    this.#output.writeControl(control, undefined, {
      isCurrent: () => this.#pendingHandshake === control,
      apply: () => this.clearHandshake()
    });

    return !this.hasPendingHandshake;
  }

  resumeClose(): boolean {
    const close = this.#pendingClose;

    if (close === undefined) return true;

    this.#output.writeControl({ kind: FrameKind.Close, reason: close.reason }, close.connection, {
      isCurrent: () => this.#pendingClose === close,
      apply: () => this.clearClose()
    });

    return !this.hasPendingClose;
  }

  cancelHandshake(): void {
    if (this.#pendingHandshake === undefined) return;
    this.#pendingHandshake = undefined;
    this.#transport.refreshCapacity();
  }

  clearHandshake(): void {
    this.#pendingHandshake = undefined;
  }

  clearClose(): void {
    this.#pendingClose = undefined;
  }
}
