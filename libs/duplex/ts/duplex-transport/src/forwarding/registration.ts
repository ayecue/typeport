import { Bundle } from '@typeport/duplex-strategy';

import { ErrorCode, type Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '../errors/channel.js';
import { isErrorCode } from '../errors/code.js';
import { Route } from '../frame/route.js';
import type { Endpoint, InboundSlice } from '../endpoint/table.js';
import type { Transport } from '../connection.js';
import { ContextRegistry, type EndpointAttachment } from '../context.js';
import { InboundAliasTable } from '../input/aliases.js';
import type { WriteReceipt } from '../output/submission/receipt.js';
import type { TransportWriter } from '../output/writer.js';
import { RelayActivityKind, ForwardBatch, type RelayActivity } from './batch.js';

export interface RelayTarget {
  close(reason: ErrorCode): void;
}

export interface RelayListener {
  activate(): void;
  updateTarget(target: RelayTarget | undefined): void;
  receive(bytes: Uint8Array, acknowledge: () => void): void;
  completeWrite(): void;
  close(reason: ErrorCode): void;
  disconnect(reason: ErrorCode): void;
}

interface CloseWrite {
  readonly connection: number;
  readonly reason: ErrorCode;
}

/** Transport integration for one raw route. Only this object can exercise its reservation and receipt. */
export class RelayRegistration {
  readonly #transport: Transport;
  readonly #writer: TransportWriter;
  readonly #attachment: EndpointAttachment;
  readonly #channel: number;
  readonly #role: Role;
  readonly #bundle: Bundle;
  readonly #aliases = new InboundAliasTable();
  #listener: RelayListener | undefined;
  #active = false;
  #detached = false;
  #finishing = false;
  #pending: ForwardBatch | CloseWrite | undefined;
  #probing = false;
  #receipt: WriteReceipt | undefined;
  #target: (RelayTarget & { readonly connection: number }) | undefined;
  #resume: (() => void) | undefined;

  readonly #endpoint: Endpoint = {
    activate: () => {
      if (this.#detached || this.#finishing) return;
      this.#active = true;
      this.#listener!.activate();
    },
    receive: (slice) => this.#receive([slice]),
    receiveSlices: (slices) => this.#receive(slices),
    hasPendingOutput: () => this.#pending !== undefined || this.#receipt !== undefined,
    needsCapacity: (limit = Infinity) =>
      this.#pending !== undefined && (!(this.#pending instanceof ForwardBatch) || this.#pending.size <= limit),
    resumeWrites: () => {
      try {
        this.#tryWrite();
      } catch (error) {
        this.#disconnect(ErrorCode.ConnectionLoss);
        throw error;
      }
    },
    handleDisconnect: () => this.#disconnect(ErrorCode.ConnectionLoss),
    close: (reason) => {
      if (this.#transport.endReason !== undefined) return this.#disconnect(reason);
      if (!this.#listener) return this.detach();
      this.#close(reason);
    }
  };

  constructor(transport: Transport, channel: number, localRole: Role, bundle: Bundle = Bundle.COMMON) {
    const { writer, reserve } = ContextRegistry.get(transport);
    const key = Bundle.getId(bundle);

    if (!Number.isSafeInteger(key)) throw new TypeError('Invalid bundle key');
    this.#bundle = bundle === Bundle.COMMON ? Bundle.COMMON : Bundle.createWithKey(key);
    this.#transport = transport;
    this.#writer = writer;
    this.#channel = channel;
    this.#role = localRole;
    writer.requireWriteCompletion();
    if (transport.endReason !== undefined) throw ChannelError.createChannelEnd(transport.endReason);
    this.#attachment = reserve(channel, localRole, this.#endpoint);
  }

  start(listener: RelayListener): void {
    if (this.#listener || this.#detached) throw new TypeError('The relay registration has started or ended');
    this.#listener = listener;
    this.#attachment.publish();
    try {
      this.#attachment.start();
    } catch (error) {
      this.#abortStartup();
      throw error;
    }
  }

  #abortStartup(): void {
    if (this.#detached) return;
    try {
      this.#close(ErrorCode.ClosedChannel);
    } finally {
      if (!this.#finishing) this.detach();
    }
  }

  #close(reason: ErrorCode): void {
    try {
      this.#listener!.close(reason);
    } catch (error) {
      this.detach();
      throw error;
    }
  }

  #updateTarget(activity: readonly RelayActivity[]): void {
    const previous = this.#target;

    for (const { kind, connection } of activity) {
      if (kind === RelayActivityKind.Close) {
        if (this.#target?.connection === connection) this.#target = undefined;
        continue;
      }

      if (kind === RelayActivityKind.Route && this.#target) continue;

      const registration = this;
      const target = Object.freeze({
        connection,
        close(reason: ErrorCode) {
          if (this !== target || registration.#target !== target)
            throw new TypeError('The relay destination has expired');
          registration.#finish(connection, reason);
        }
      });

      this.#target = target;
    }

    if (previous === this.#target) return;
    this.#listener!.updateTarget(this.#target);
  }

  #receive(slices: InboundSlice[]): void {
    if (this.#detached || this.#finishing) return;

    const listener = this.#listener!;

    if (this.#resume) return this.#close(ErrorCode.Overload);

    const { bytes, activity } = ForwardBatch.encode(slices, this.#channel, this.#role);
    const resume = () => {
      if (this.#resume !== resume) return;
      this.#resume = undefined;
      this.#transport.resume();
    };

    this.#resume = resume;
    try {
      this.#transport.pause();
      if (this.#resume !== resume) return;
      this.#updateTarget(activity);
      if (this.#resume === resume) listener.receive(bytes, resume);
    } catch (error) {
      this.#disconnect(ErrorCode.ConnectionLoss);
      throw error;
    }
  }

  forward(bytes: Uint8Array): void {
    if (!this.#active || !this.#canWrite) throw new TypeError('The relay cannot accept a batch');

    const batch = new ForwardBatch(bytes, this.#channel, this.#role, this.#aliases);

    this.#pending = batch;
    try {
      this.#updateTarget(batch.activity);
      this.#tryWrite();
    } catch (error) {
      this.#disconnect(ErrorCode.ConnectionLoss);
      throw error;
    }
  }

  get #canWrite(): boolean {
    return (
      !this.#detached && !this.#finishing && !this.#pending && !this.#receipt && this.#transport.endReason === undefined
    );
  }

  #finish(connection: number, reason: ErrorCode): void {
    if (!this.#canWrite || !this.#listener) throw new TypeError('The relay cannot close a connection');
    if (!isErrorCode(reason)) throw new TypeError('Invalid relay close');
    this.#finishing = true;
    this.#pending = { connection, reason };
    try {
      this.#resume?.();
      this.#tryWrite();
    } catch (error) {
      this.detach();
      throw error;
    }
  }

  #tryWrite(): void {
    const write = this.#pending;

    if (write === undefined || this.#probing || this.#detached) return;

    let admitted: boolean;

    this.#probing = true;
    try {
      admitted =
        write instanceof ForwardBatch
          ? this.#writer.canForward(this.#endpoint, write.size, () => this.#pending === write)
          : this.#writer.hasCapacity;
    } finally {
      this.#probing = false;
    }

    if (this.#pending !== write) return;
    if (!admitted) return this.#writer.requestCapacity();

    const requiresTracking =
      write instanceof ForwardBatch ? write.write(this.#writer, this.#bundle) : this.#writeClose(write);

    this.#pending = undefined;
    if (!requiresTracking) return this.#complete();

    const receipt = {
      peer: Route.getPeerKey({ from: this.#role, channel: this.#channel, connection: undefined }),
      completeWrite: () => {
        if (this.#receipt !== receipt) return;
        this.#receipt = undefined;
        this.#complete();
      }
    };

    this.#receipt = receipt;
    this.#writer.track(receipt);
  }

  #writeClose({ connection, reason }: CloseWrite): boolean {
    const route = { from: this.#role, channel: this.#channel, connection };
    const encoder = this.#writer.beginForward(route, this.#bundle);

    try {
      encoder.writeControl({ kind: FrameKind.Close, reason });
    } catch (error) {
      this.#writer.discard();
      throw error;
    }

    return this.#writer.commitForward();
  }

  #complete(): void {
    if (this.#finishing) return this.detach();
    try {
      this.#listener!.completeWrite();
    } catch (error) {
      this.detach();
      throw error;
    }
  }

  #disconnect(reason: ErrorCode): void {
    const listener = this.#listener;

    try {
      this.detach();
    } finally {
      listener?.disconnect(reason);
    }
  }

  detach(): void {
    if (this.#detached) return;
    this.#detached = true;
    this.#listener = undefined;
    this.#pending = undefined;
    this.#target = undefined;
    if (this.#receipt) this.#writer.untrack(this.#receipt);
    this.#receipt = undefined;
    this.#aliases.clear();
    try {
      this.#resume?.();
    } finally {
      this.#attachment.detach();
    }
  }
}
