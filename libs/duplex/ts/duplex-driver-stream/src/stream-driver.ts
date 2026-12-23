import type { ChildProcessByStdio } from 'node:child_process';
import { Socket } from 'node:net';
import type { Readable, Writable } from 'node:stream';

import { Driver, type Receiver } from '@typeport/duplex-core';
import { CONTINUATION, LengthEnvelope } from '@typeport/typecast-binary';
import { RecordStream } from '@typeport/typecast-stream';

export class StreamDriver extends Driver {
  readonly transport: string;
  readonly #readable: Readable;
  readonly #writable: Writable;

  constructor(readable: Readable, writable: Writable, transport = 'stream') {
    super();
    this.transport = transport;
    this.#readable = readable;
    this.#writable = writable;
  }

  static createFromStdio(): StreamDriver {
    return new StreamDriver(process.stdin, process.stdout, 'stdio');
  }

  static createFromChild(child: ChildProcessByStdio<Writable, Readable, Readable | null>): StreamDriver {
    return new StreamDriver(child.stdout, child.stdin, 'stdio');
  }

  static createFromTcp(socket: Socket): StreamDriver {
    socket.setNoDelay(true);

    return new StreamDriver(socket, socket, 'tcp');
  }

  open(receiver: Receiver): () => void {
    const stream = new RecordStream(LengthEnvelope.instance);
    const receive = (batch: Uint8Array) => receiver.receive(batch);
    const receiveReusable = receiver.receiveReusable?.bind(receiver);
    const handleData = (bytes: Uint8Array) => {
      try {
        stream.process(bytes, receive, receiveReusable);
      } catch {
        receiver.handleDisconnect();
      }
    };

    const handleEnd = () => receiver.handleDisconnect();
    const handleError = () => receiver.handleDisconnect();

    this.#readable.on('data', handleData);
    this.#readable.on('end', handleEnd);
    this.#readable.on('error', handleError);
    this.#writable.on('error', handleError);

    return () => {
      this.#readable.off('data', handleData);
      this.#readable.off('end', handleEnd);
      this.#readable.off('error', handleError);
      this.#writable.off('error', handleError);
    };
  }

  send(batch: Uint8Array): void {
    if (!this.#writable.writable) return;

    const stream = this.#writable;

    if (stream instanceof Socket && batch.length >= Buffer.poolSize / 2) {
      // The transport transfers an independently owned batch. Write the header
      // and payload together without another payload copy.
      stream.cork();
      try {
        stream.write(LengthEnvelope.instance.createHeader(batch.length));
        stream.write(batch);
      } finally {
        stream.uncork();
      }

      return;
    }

    if (batch.length < CONTINUATION) {
      // The one-byte varuint is the length itself. Fill the entire record before writing it.
      const record = Buffer.allocUnsafe(batch.length + 1);

      record[0] = batch.length;
      record.set(batch, 1);
      stream.write(record);

      return;
    }

    stream.write(Buffer.concat([LengthEnvelope.instance.createHeader(batch.length), batch]));
  }

  override deferStreamFlush(flush: () => void): void {
    // Inside a microtask, Node drains the remaining promise jobs before the next tick.
    // This lets the final item and the handler's return value share one socket write.
    process.nextTick(flush);
  }

  override getQueuedBytes(): number {
    return this.#writable.writableLength;
  }

  override pause(): void {
    this.#readable.pause();
  }

  override resume(): void {
    this.#readable.resume();
  }
}
