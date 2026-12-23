import { once } from 'node:events';
import { createConnection, createServer, Socket } from 'node:net';
import { PassThrough, Writable } from 'node:stream';

import { describe, expect, it } from 'vitest';

import { StreamDriver } from '../src/index.js';
import { stubReceiver, encode } from './support/stream-driver.js';

describe('StreamDriver', () => {
  it('offers split batches for reuse and keeps retained records intact', () => {
    const input = new PassThrough();
    const records: Uint8Array[] = [];

    new StreamDriver(input, new PassThrough()).open({
      receive: (batch) => records.push(batch),
      receiveReusable(batch) {
        records.push(batch);

        return records.length === 1;
      },
      handleDisconnect: () => {
        throw new Error('unexpected disconnect');
      }
    });
    for (const byte of [1, 2, 3]) {
      input.write(Buffer.from([2, byte]));
      input.write(Buffer.from([byte]));
    }

    expect(records[0]).toBe(records[1]);
    expect(records[1]).not.toBe(records[2]);
    expect([...records[1]!]).toEqual([2, 2]);
    expect([...records[2]!]).toEqual([3, 3]);
  });

  it('keeps large socket batches framed in order and respects an outer cork', async () => {
    const server = createServer();

    server.listen(0, '127.0.0.1');
    await once(server, 'listening');

    const address = server.address();

    if (!address || typeof address === 'string') throw new Error('expected a TCP address');

    const connected = once(server, 'connection');
    const sender = createConnection(address.port, '127.0.0.1');
    const [receiver] = (await connected) as [Socket];
    const driver = StreamDriver.createFromTcp(sender);
    const large = Buffer.alloc(128 * 1024, 17);
    const batches: Buffer[] = [];

    try {
      const received = new Promise<void>((resolve, reject) => {
        StreamDriver.createFromTcp(receiver).open({
          receive(batch) {
            batches.push(Buffer.from(batch));
            if (batches.length !== 3) return;
            resolve();
          },
          handleDisconnect: () => reject(new Error('unexpected disconnect'))
        });
      });

      sender.cork();
      driver.send(Uint8Array.of(1));
      driver.send(large);
      driver.send(Uint8Array.of(2));
      expect(sender.writableCorked).toBe(1);
      expect(driver.getQueuedBytes()).toBe(large.length + 7);
      sender.uncork();
      await received;
      expect(batches).toEqual([Buffer.from([1]), large, Buffer.from([2])]);
    } finally {
      sender.destroy();
      receiver.destroy();
      server.close();
    }
  });

  it('should write each batch after its length', () => {
    const writtenStream = new PassThrough();
    const driver = new StreamDriver(new PassThrough(), writtenStream);

    driver.send(new Uint8Array([7, 8]));
    expect([...(writtenStream.read() as Uint8Array)]).toEqual([2, 7, 8]);
  });

  it('frames short records independently across the one-byte length boundary', () => {
    const output = new PassThrough();
    const driver = new StreamDriver(new PassThrough(), output);

    for (const size of [0, 1, 127, 128, 127]) {
      const batch = new Uint8Array(size + 2).fill(7).subarray(1, size + 1);

      driver.send(batch);

      const record = output.read() as Uint8Array;
      const header = size < 128 ? [size] : [128, 1];

      expect([...record]).toEqual([...header, ...batch]);
      record.fill(0);
    }
  });

  it('should count the bytes the stream has not written yet', () => {
    const stalledStream = new Writable({ write: () => {} });
    const driver = new StreamDriver(new PassThrough(), stalledStream);

    driver.send(new Uint8Array([7, 8]));
    driver.send(new Uint8Array([9]));
    expect(driver.getQueuedBytes()).toBe(5);
  });

  it('should name its transport by what it is over', () => {
    const transports = [
      new StreamDriver(new PassThrough(), new PassThrough()),
      StreamDriver.createFromTcp(new Socket())
    ].map((driver) => driver.transport);

    expect(transports).toEqual(['stream', 'tcp']);
  });

  it('should hand on the batches whose bytes arrived, however they were split', () => {
    const readable = new PassThrough();
    const receiver = stubReceiver();

    new StreamDriver(readable, new PassThrough()).open(receiver);

    const bytes = Buffer.concat([encode([1, 2, 3]), encode([4])]);

    readable.write(bytes.subarray(0, 5));
    readable.write(bytes.subarray(5));
    expect(receiver.batches).toEqual([[1, 2, 3], [4]]);
  });

  it('should tell the receiver when the stream ends', async () => {
    const readable = new PassThrough();
    const receiver = stubReceiver();

    new StreamDriver(readable, new PassThrough()).open(receiver);
    readable.resume();
    readable.end();
    await new Promise((resolve) => readable.once('end', resolve));
    expect(receiver.disconnections).toBe(1);
  });

  it('should stop handing on batches once closed', () => {
    const readable = new PassThrough();
    const receiver = stubReceiver();
    const stop = new StreamDriver(readable, new PassThrough()).open(receiver);

    stop();
    readable.write(encode([1]));
    expect(receiver.batches).toEqual([]);
  });
});
