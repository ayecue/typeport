import { ErrorCode, type Role, type Protocol } from '@typeport/duplex-core';
import { handleError } from '@typeport/handle-error';
import type { RouteEventSink } from '../monitoring/events.js';

import type { Scheduler } from '../scheduler/contract.js';
import type { DispatchAccess, EndpointOutput, FragmentMarkAccess } from './access.js';
import type { EndpointDispatch } from '../dispatch/endpoint.js';
import type { Endpoint } from './table.js';
import type { Transport } from '../connection.js';
import { ContextRegistry, type EndpointAttachment, type TransportContext } from '../context.js';
import { EndpointWriter } from './output/writer.js';

export class EndpointRegistration {
  readonly #context: TransportContext;
  readonly #channel: number;
  readonly #role: Role;
  readonly #output: EndpointWriter;
  readonly #dispatch: EndpointDispatch;
  readonly #secure: boolean;
  #attachment: EndpointAttachment | undefined;
  #isDetached = false;
  #closing = false;

  readonly scheduler: Scheduler;
  readonly log: RouteEventSink | undefined;
  readonly metrics: { recordMalformedSlice(): void } | undefined;

  constructor(
    transport: Transport,
    protocol: Pick<Protocol, 'channelId' | 'channel' | 'security' | 'signed'>,
    role: Role
  ) {
    const context = ContextRegistry.get(transport);
    const { channel, channelId, security, signed } = protocol;

    this.#context = context;
    this.#role = role;
    this.#channel = channelId;
    this.#secure = context.security.matchesSecurity(security, signed ?? false);
    this.scheduler = context.scheduler;
    this.log = context.log?.createRoute(channel, role);
    if (context.metrics) this.metrics = { recordMalformedSlice: () => context.metrics!.recordMalformedSlice() };
    this.#dispatch = context.dispatch.register();
    this.#output = new EndpointWriter(
      channelId,
      role,
      context.writer,
      () => this.#secure && this.isAttached && context.isStarted()
    );
    Object.freeze(this);
  }

  get dispatch(): DispatchAccess & FragmentMarkAccess {
    return this.#dispatch;
  }

  get writer(): EndpointOutput & Pick<EndpointWriter, 'tryWriteSegment' | 'tryWriteStreamItem'> {
    return this.#output;
  }

  /** A reserved route belongs to this endpoint even before it can receive input. */
  get isAttached(): boolean {
    return this.#attachment !== undefined;
  }

  get endReason(): ErrorCode | undefined {
    return this.#context.transport.endReason;
  }

  get startupFailure(): ErrorCode | undefined {
    const { hasFailed, failureReason } = this.#context.security;

    if (!this.#secure) return ErrorCode.Insecure;

    return hasFailed ? failureReason : this.endReason;
  }

  /** Core major in the unauthenticated batch header of the failed secure handshake, if it differs from the local one. */
  get peerCore(): number | undefined {
    return this.#context.security.peerCore;
  }

  createRandomBytes(): Uint8Array {
    return this.#context.transport.driver.createRandomBytes();
  }

  /**
   * Transport sends at most one close or disconnect notification and releases the registration
   * even if the callback throws. An endpoint with a pending final Close must detach after commit.
   */
  attach(endpoint: Endpoint): void {
    if (this.#isDetached || this.#attachment !== undefined) throw new TypeError('Endpoint registration already used');

    const endReason = this.endReason;

    if (endReason !== undefined) {
      this.detach();

      return endpoint.close(endReason);
    }

    try {
      const attachment = this.#context.reserve(this.#channel, this.#role, endpoint, {
        handleDisconnect: () => this.#close(endpoint, ErrorCode.ConnectionLoss),
        close: (reason) => this.#close(endpoint, reason)
      });

      this.#attachment = attachment;
      if (!this.#secure) {
        attachment.reject(() => {
          this.scheduler.defer(() => {
            if (this.endReason !== undefined) return;
            this.#close(endpoint, ErrorCode.Insecure);
          });
        });

        return;
      }

      attachment.publish();
      attachment.start();
    } catch (error) {
      try {
        // After EOF the transport may still be dispatching work before a peer Close.
        if (!this.isAttached) this.detach();
        else if (this.endReason === undefined) this.#close(endpoint, ErrorCode.ClosedChannel);
      } catch (cleanupError) {
        handleError(cleanupError, this);
      }

      throw error;
    }
  }

  #close(endpoint: Endpoint, reason: ErrorCode): void {
    if (!this.isAttached) return;
    if (this.#closing) {
      if (this.endReason !== undefined) this.detach();

      return;
    }

    this.#closing = true;
    try {
      if (this.endReason === ErrorCode.ConnectionLoss) endpoint.handleDisconnect();
      else endpoint.close(reason);
    } finally {
      this.#finishClose(endpoint);
    }
  }

  #finishClose(endpoint: Endpoint): void {
    // Input during startup can already have committed an Ack.
    if (this.isAttached && this.#secure && this.endReason === undefined) {
      let pending = false;

      try {
        pending = endpoint.hasPendingClose?.() ?? false;
      } catch (error) {
        handleError(error, this);
      }

      if (pending) return this.#dispatch.revoke();
    }

    this.detach();
  }

  readonly detach = (): void => {
    if (this.#isDetached) return;

    const attachment = this.#attachment;

    this.#isDetached = true;
    this.#attachment = undefined;
    try {
      this.#output.revoke();
    } finally {
      try {
        this.#dispatch.revoke();
      } finally {
        attachment?.detach();
      }
    }
  };
}
