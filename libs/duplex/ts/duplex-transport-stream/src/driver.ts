import type { Readable, Writable } from 'node:stream';

import {
  Driver,
  Submission,
  Transport,
  WriteCompletion,
  type Receiver,
  type TransportOptions
} from '@typeport/duplex-transport';
import { ErrorCode, type Capabilities } from '@typeport/duplex-core';

import { StreamAttachment } from './attachment.js';
import { StreamBinding, type StreamSocket } from './binding.js';
import { Cleanup } from './lifecycle/cleanup.js';
import { StreamSession } from './session.js';
import type { ChildPipes } from './stdio/pipes.js';

enum StreamKind {
  Stream,
  Tcp,
  Stdio
}

export class StreamDriver extends Driver {
  override readonly transport: string;
  override readonly capabilities: Capabilities;
  override readonly writeCompletion = WriteCompletion.Tracked;
  readonly #cleanup = new Cleanup(this);
  #binding: StreamBinding | undefined;
  #session: StreamSession | undefined;
  readonly #connect?: () => StreamSocket;
  #prepared = false;
  #opened = false;
  #disposed = false;
  #paused = false;

  private constructor(
    kind: StreamKind,
    attachments: readonly StreamAttachment[],
    source: { input: Readable; output: Writable; owned?: boolean } | (() => StreamSocket)
  ) {
    super();
    this.transport = StreamKind[kind].toLowerCase();
    this.capabilities = StreamAttachment.combine(attachments);
    Object.defineProperty(this, 'capabilities', { writable: false, configurable: false });
    if (typeof source === 'function') this.#connect = source;
    else this.#binding = new StreamBinding(this.#cleanup, source.input, source.output, source.owned);
  }

  /** Borrowed streams remain open and leased until all submitted writes settle. */
  static createFromStreams(
    input: Readable,
    output: Writable,
    attachments: readonly StreamAttachment[],
    owned = false
  ): StreamDriver {
    return new StreamDriver(StreamKind.Stream, attachments, { input, output, owned });
  }

  static createFromStdio(attachments: readonly StreamAttachment[]): StreamDriver {
    return new StreamDriver(StreamKind.Stdio, attachments, { input: process.stdin, output: process.stdout });
  }

  /** Ownership extends only to the pipes. The caller supervises the child. */
  static createFromChild(child: ChildPipes, attachments: readonly StreamAttachment[], owned = false): StreamDriver {
    return new StreamDriver(StreamKind.Stdio, attachments, { input: child.stdout, output: child.stdin, owned });
  }

  static createFromTcp(socket: StreamSocket, attachments: readonly StreamAttachment[], owned = false): StreamDriver {
    if (!StreamBinding.isSocket(socket)) throw new TypeError('Expected a TCP socket');

    return new StreamDriver(StreamKind.Tcp, attachments, { input: socket, output: socket, owned });
  }

  static createForDial(connect: () => StreamSocket, attachments: readonly StreamAttachment[]): StreamDriver {
    return new StreamDriver(StreamKind.Tcp, attachments, connect);
  }

  prepare(options?: TransportOptions): ReturnType<typeof Transport.prepare> {
    if (this.#prepared || this.#opened || this.#disposed) throw new TypeError('Stream already in use or disposed');
    this.#prepared = true;
    try {
      return Transport.prepare(this, options);
    } catch (error) {
      this.#cleanup.abort(() => this.dispose());
      throw error;
    }
  }

  override get reportsSubmissionFailures(): boolean {
    return true;
  }

  // An idle connection still needs to observe EOF, including while a listener has no routes.
  override setIdle(): void {}

  open(receiver: Receiver): () => void {
    if (this.#disposed || this.#opened) throw new TypeError('Stream already opened or disposed');
    this.#opened = true;
    try {
      this.#binding ??= this.#bindSocket();

      const { output } = this.#binding;

      if (!this.#connect && this.transport === 'tcp' && StreamBinding.isSocket(output)) output.setNoDelay(true);
      if (this.#disposed) throw new TypeError('Stream disposed during setup');

      const session = new StreamSession(this.#binding, receiver, () => {
        this.#session = undefined;
        this.dispose();
      });

      this.#session = session;
      session.open(this.#paused);

      return session.close;
    } catch (error) {
      this.#cleanup.abort(() => this.dispose());
      throw error;
    }
  }

  #bindSocket(): StreamBinding {
    const socket = this.#connect!();

    if (!StreamBinding.isSocket(socket)) throw new TypeError('Expected a TCP socket');
    try {
      if (this.#disposed) throw new TypeError('Stream disposed during connection');

      return new StreamBinding(this.#cleanup, socket, socket, true);
    } catch (error) {
      this.#cleanup.abort(() => socket.destroy());
      throw error;
    }
  }

  dispose(): void {
    if (this.#disposed) return;
    this.#disposed = true;

    const binding = this.#binding;

    this.#binding = undefined;
    this.#cleanup.run(
      () => this.#session?.close(),
      () => binding?.dispose()
    );
  }

  submit(batch: Uint8Array, sequence: number): Submission {
    return this.#session?.writer.submit(batch, sequence) ?? Submission.fail(ErrorCode.ConnectionLoss);
  }

  override deferStreamFlush(flush: () => void): void {
    // Inside a microtask, Node drains promise callbacks before nextTick.
    process.nextTick(flush);
  }

  override getQueuedBytes(): number {
    return this.#binding?.output.writableLength ?? 0;
  }

  override get isWritable(): boolean {
    return this.#session !== undefined && !this.notifiesCapacity;
  }

  override get notifiesCapacity(): boolean {
    return this.#session?.writer.needsDrain ?? false;
  }

  override pause(): void {
    this.#paused = true;
    this.#session?.reader.pause();
  }

  override resume(): void {
    if (!this.#paused) return;
    this.#paused = false;
    this.#session?.reader.resume();
  }
}
