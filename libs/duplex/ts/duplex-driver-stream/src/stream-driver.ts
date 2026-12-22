import type { ChildProcessByStdio } from 'node:child_process';
import type { Socket } from 'node:net';
import type { Readable, Writable } from 'node:stream';

import { Driver, type Receiver } from '@typeport/duplex-core';
import { LengthEnvelope } from '@typeport/typecast-binary';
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
    const handleData = (bytes: Uint8Array) => {
      try {
        stream.process(bytes, receive);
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
    this.#writable.write(RecordStream.enclose(LengthEnvelope.instance, batch));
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
