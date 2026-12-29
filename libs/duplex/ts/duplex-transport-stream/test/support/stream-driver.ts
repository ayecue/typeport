import { PassThrough, type Writable } from 'node:stream';

import { Role } from '@typeport/duplex-core';
import { LengthEnvelope } from '@typeport/typecast-binary';

import { StreamAttachment, StreamDriver } from '../../src/index.js';

export const clientAttachments = Object.freeze([StreamAttachment.create(Role.Client)]);

export function createClientDriver(input: PassThrough, output: Writable) {
  return StreamDriver.createFromStreams(input, output, clientAttachments);
}

export function createProviderDriver(input: PassThrough, output: Writable = new PassThrough()) {
  return StreamDriver.createFromStreams(input, output, [StreamAttachment.create(Role.Provider)]);
}

export function stubReceiver(): {
  batches: number[][];
  disconnections: number;
  receive(batch: Uint8Array): void;
  handleDisconnect(): void;
} {
  const batches: number[][] = [];
  const receiver = {
    batches,
    disconnections: 0,
    receive: (batch: Uint8Array) => batches.push([...batch]),
    handleDisconnect: () => {
      receiver.disconnections += 1;
    }
  };

  return receiver;
}

export function encode(batch: number[]): Uint8Array {
  return new Uint8Array([...LengthEnvelope.instance.createHeader(batch.length), ...batch]);
}
