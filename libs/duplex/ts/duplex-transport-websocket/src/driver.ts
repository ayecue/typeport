import { ErrorCode, type Capabilities } from '@typeport/duplex-core';
import {
  FailureCategory,
  Driver,
  Submission,
  SubmissionKind,
  WriteCompletion,
  type Receiver,
  type RecordCapacity
} from '@typeport/duplex-transport';

import { WebSocketAttachment } from './attachment.js';
import { MessageReader } from './io/message.js';
import { NativeSender } from './io/sender.js';
import { closeSocket } from './io/shutdown.js';
import { isNativeSocket, type WebSocketFactory, type WebSocketLike } from './io/socket.js';
import { WebSocketLimits, type WebSocketOptions } from './limits.js';

export class WebSocketDriver extends Driver {
  static readonly #ownedSockets = new WeakSet<WebSocketLike>();
  readonly transport = 'websocket';
  override readonly capabilities: Capabilities;
  override readonly writeCompletion: WriteCompletion;
  readonly #limits: WebSocketLimits;
  #createSocket: (() => WebSocketLike) | undefined;
  #socket: WebSocketLike | undefined;
  #reader: MessageReader | undefined;
  #sender: NativeSender | undefined;
  #receiver: Receiver | undefined;
  #release: (() => void) | undefined;
  #disposed = false;

  constructor(
    source: WebSocketLike | WebSocketFactory,
    attachments: readonly WebSocketAttachment[],
    options?: WebSocketOptions,
    release?: () => void
  ) {
    super();
    this.#limits = new WebSocketLimits(options);
    this.#reader = new MessageReader(this.#limits.maxPayload, (reason) => this.#disconnect(reason));
    this.#release = release;
    this.capabilities = WebSocketAttachment.combine(attachments);
    if ('createSocket' in source) {
      this.#createSocket = source.createSocket.bind(source);
      this.writeCompletion = source.native ? WriteCompletion.Tracked : WriteCompletion.Untracked;
    } else {
      this.writeCompletion = isNativeSocket(source) ? WriteCompletion.Tracked : WriteCompletion.Untracked;
      this.#bind(source);
    }

    Object.freeze(this);
  }

  #bind(socket: WebSocketLike): void {
    if (socket.readyState !== 0 && socket.readyState !== 1) throw new TypeError('WebSocket has closed');
    if (WebSocketDriver.#ownedSockets.has(socket)) throw new TypeError('WebSocket already adopted');
    WebSocketDriver.#ownedSockets.add(socket);
    this.#socket = socket;

    const native = isNativeSocket(socket) ? socket : undefined;

    this.#sender = native && new NativeSender(native);
    try {
      socket.addEventListener('error', this.#handleError);
      socket.addEventListener('open', this.#handleOpen);
      if (!!native !== (this.writeCompletion === WriteCompletion.Tracked))
        throw new TypeError('Unexpected WebSocket completion mode');
      socket.binaryType = 'arraybuffer';
      native?.pause();
    } catch (error) {
      this.dispose();
      throw error;
    }
  }

  open(receiver: Receiver): () => void {
    if (this.#receiver || this.#disposed) throw new TypeError('WebSocket driver already started or disposed');

    try {
      if (this.#createSocket) {
        const create = this.#createSocket;

        this.#createSocket = undefined;

        const newSocket = create();

        if (this.#disposed) {
          closeSocket(newSocket, true);
          throw new Error('WebSocket driver disposed during connection');
        }

        this.#bind(newSocket);
      }

      const socket = this.#socket;
      const reader = this.#reader;

      if (!socket || !reader) throw new TypeError('Missing WebSocket connection');
      this.#receiver = receiver;
      socket.addEventListener('close', this.#handleClose);
      if (socket.readyState > 1) this.#disconnect(ErrorCode.ConnectionLoss);
      else reader.start(receiver, socket);
    } catch (error) {
      this.dispose();
      throw error;
    }

    return () => this.#stop(false);
  }

  // The socket cannot be reopened when the next endpoint attaches.
  setIdle(): void {}

  override get isWritable(): boolean {
    return this.#receiver !== undefined && this.#socket?.readyState === 1;
  }

  override get notifiesCapacity(): boolean {
    return this.#receiver !== undefined && this.#socket?.readyState === 0;
  }

  override get reportsSubmissionFailures(): boolean {
    return this.writeCompletion === WriteCompletion.Tracked;
  }

  override getQueuedBytes(): number {
    return this.#socket?.bufferedAmount ?? 0;
  }

  /** Without its frame header, which `bufferedAmount` can include for earlier records. */
  override get recordCapacity(): RecordCapacity {
    const limit = this.#limits.maxPendingBytes;

    return { available: Math.max(0, limit - this.getQueuedBytes()), limit };
  }

  submit(batch: Uint8Array, sequence: number): Submission {
    const receiver = this.#receiver;

    const socket = this.#socket;

    if (!receiver || !socket || !this.isWritable) return Submission.fail(ErrorCode.ConnectionLoss);
    if (batch.byteLength > this.#limits.maxPendingBytes - this.getQueuedBytes()) {
      this.dispose();

      return Submission.fail(ErrorCode.Overload);
    }

    const bytes = batch.buffer instanceof ArrayBuffer ? (batch as Uint8Array<ArrayBuffer>) : new Uint8Array(batch);

    try {
      if (this.#sender) {
        const result = this.#sender.submit(bytes, (error) => {
          if (this.#receiver !== receiver) return;
          if (error) this.#disconnect(ErrorCode.ConnectionLoss, FailureCategory.Write);
          else receiver.completeWrite?.(sequence);
        });

        if (result.kind === SubmissionKind.Failure) this.dispose();

        return result;
      }

      socket.send(bytes);
    } catch {
      this.dispose();

      return Submission.fail(
        ErrorCode.ConnectionLoss,
        this.reportsSubmissionFailures ? FailureCategory.Write : undefined
      );
    }

    return Submission.UNTRACKED;
  }

  override pause(): void {
    if (this.#disposed) return;
    this.#reader?.pause();
  }

  override resume(): void {
    this.#reader?.resume();
  }

  readonly #handleOpen = (): void => {
    if (isNativeSocket(this.#socket) && (!this.#receiver || this.#reader?.paused)) this.#socket.pause();
    this.#receiver?.resumeWrites?.();
  };

  readonly #handleError = ({ error }: { error?: unknown }): void => {
    // An adopted socket can fail while prepared. open() checks its state before reading.
    if (!this.#receiver) return;

    const oversized = error instanceof Error && 'code' in error && error.code === 'WS_ERR_UNSUPPORTED_MESSAGE_LENGTH';

    this.#disconnect(oversized ? ErrorCode.Overload : ErrorCode.ConnectionLoss);
  };

  readonly #handleClose = ({ wasClean }: { wasClean: boolean }): void => {
    if (!wasClean) return this.#disconnect(ErrorCode.ConnectionLoss);
    this.#reader?.finish(this.#endOfStream);
  };

  readonly #endOfStream = (): void => {
    const receiver = this.#receiver;

    this.#stop(false);
    if (receiver?.handleEndOfStream) receiver.handleEndOfStream();
    else receiver?.handleDisconnect(ErrorCode.ConnectionLoss);
  };

  #disconnect(reason: ErrorCode, failure?: FailureCategory.Write): void {
    const receiver = this.#receiver;

    this.dispose();
    receiver?.handleDisconnect(reason, failure);
  }

  dispose(): void {
    this.#stop(true);
  }

  #stop(abort: boolean): void {
    if (this.#disposed) return;

    const socket = this.#socket;
    const reader = this.#reader;

    this.#disposed = true;
    // The listener must release application handles after the receiver publishes the disconnect.
    if (this.#release) queueMicrotask(this.#release);
    this.#release = undefined;
    this.#createSocket = undefined;
    this.#socket = undefined;
    this.#receiver = undefined;
    this.#reader = undefined;
    this.#sender?.cancel();
    this.#sender = undefined;
    if (!socket || !reader) return;
    reader.dispose();
    socket.removeEventListener('message', reader.receive);
    socket.removeEventListener('open', this.#handleOpen);
    socket.removeEventListener('close', this.#handleClose);
    socket.removeEventListener('error', this.#handleError);
    closeSocket(socket, abort);
  }
}
