import { ErrorCode, Role } from '@typeport/duplex-core';
import { Submission, Transport } from '@typeport/duplex-transport';
import { BATCH_RECEIVE_TAG, PORT_DISCONNECT_TAG } from '@typeport/duplex-local-messaging';
import { describe, afterEach, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import {
  CHANNEL,
  CONNECTION,
  createBatch,
  logFrame,
  MemoryDriver
} from '@typeport/duplex-test-support/harness/channel';
import { encode } from '@typeport/duplex-test-support/harness/frames';
import { Relay } from '../src/index.js';
import { attachSiblings } from './support/siblings.js';

describe('relay routes', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it('should release the reservation if allocating the port fails', () => {
    const owner = Transport.prepare(new MemoryDriver());

    vi.stubGlobal(
      'MessageChannel',
      class {
        constructor() {
          throw new Error('allocation failed');
        }
      }
    );
    expect(() => Relay.attach(owner.transport, CHANNEL, Role.Client)).toThrow('allocation failed');
    vi.unstubAllGlobals();

    const relay = Relay.attach(owner.transport, CHANNEL, Role.Client);

    relay.close(ErrorCode.ClosedChannel);
    relay.port.close();
    owner.dispose();
  });

  it('should wait for start and the last record before acknowledging the source', async () => {
    const driver = new MemoryDriver();
    const owner = Transport.prepare(driver);
    const relay = Relay.attach(owner.transport, CHANNEL, Role.Provider);
    const events: unknown[] = [];
    const submit = vi.spyOn(driver, 'submit').mockReturnValue(Submission.PENDING);

    relay.port.onmessage = ({ data }) => events.push(data);
    try {
      relay.port.postMessage(encode(createBatch(Role.Provider, CONNECTION, logFrame('x'.repeat(100_000)))));
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(submit).not.toHaveBeenCalled();
      owner.start();
      await vi.waitFor(() => expect(submit).toHaveBeenCalledOnce());
      driver.completeWrite(1);
      await vi.waitFor(() => expect(submit).toHaveBeenCalledTimes(2));
      driver.resumeWrites();
      driver.completeWrite(1);
      expect(events).toEqual([]);
      driver.completeWrite(2);
      await vi.waitFor(() => expect(events).toEqual([BATCH_RECEIVE_TAG]));
      await owner.transport.drain();
    } finally {
      owner.dispose();
      relay.port.close();
    }
  });

  it('should release the reader and discard a second batch while the first is pending', async () => {
    const driver = new MemoryDriver();
    const owner = Transport.prepare(driver);
    const relay = Relay.attach(owner.transport, CHANNEL, Role.Provider);
    const events: unknown[] = [];
    const resume = vi.spyOn(driver, 'resume');
    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      submit(batch, sequence);

      return Submission.PENDING;
    });
    relay.port.onmessage = ({ data }) => events.push(data);
    owner.start();
    try {
      relay.port.postMessage(encode(createBatch(Role.Provider, CONNECTION, { kind: FrameKind.Ping })));
      await vi.waitFor(() => expect(driver.postedBatches).toHaveLength(1));
      driver.deliver(Role.Provider, CONNECTION, logFrame('reverse'));
      relay.port.postMessage(encode(createBatch(Role.Provider, CONNECTION, { kind: FrameKind.Pong })));
      await vi.waitFor(() =>
        expect(events).toEqual([expect.any(Uint8Array), [PORT_DISCONNECT_TAG, ErrorCode.Overload]])
      );
      expect(resume).toHaveBeenCalledOnce();
      expect(() => Relay.attach(owner.transport, CHANNEL, Role.Provider)).toThrow(TypeError);
      driver.completeWrite(1);
      await owner.transport.drain();
      expect(driver.take().flatMap(({ frames }) => frames)).toEqual([
        { kind: FrameKind.Ping },
        { kind: FrameKind.Close, reason: ErrorCode.Overload }
      ]);
    } finally {
      owner.dispose();
      relay.port.close();
    }
  });

  it('should discard a synchronous receipt when posting then throws', async () => {
    const { port1, port2 } = new MessageChannel();
    const driver = new MemoryDriver();
    const owner = Transport.prepare(driver);
    const resume = vi.spyOn(driver, 'resume');
    let resumedDuringPost = false;

    vi.stubGlobal(
      'MessageChannel',
      class {
        readonly port1 = port1;
        readonly port2 = port2;
      }
    );
    vi.spyOn(port1, 'postMessage').mockImplementationOnce(() => {
      port1.dispatchEvent(new MessageEvent('message', { data: BATCH_RECEIVE_TAG }));
      resumedDuringPost = resume.mock.calls.length > 0;
      throw new Error('post failed');
    });

    const relay = Relay.attach(owner.transport, CHANNEL, Role.Provider);

    owner.start();
    try {
      driver.deliver(Role.Provider, CONNECTION, logFrame('reverse'));
      await owner.transport.drain();
      expect(resumedDuringPost).toBe(false);
      expect(resume).toHaveBeenCalledOnce();
      expect(driver.take().flatMap(({ frames }) => frames)).toEqual([
        { kind: FrameKind.Close, reason: ErrorCode.ConnectionLoss }
      ]);
    } finally {
      owner.dispose();
      relay.port.close();
    }
  });

  it.each([
    { first: 0, last: 1 },
    { first: 1, last: 0 }
  ])('should pause the source until both siblings acknowledge a batch (first: $first)', async ({ first, last }) => {
    const { driver, pause, resume, siblings, deliver, dispose } = attachSiblings();
    const firstSibling = siblings[first]!;
    const lastSibling = siblings[last]!;
    const createSlices = (index: number, ...texts: string[]) =>
      texts.map((text) => siblings[index]!.createSlice(Role.Client, text));

    // A source that delivers its next batch inside resume finds both relays ready for it.
    resume.mockImplementationOnce(() => deliver([1, 'd'], [0, 'e']));
    try {
      deliver([0, 'a'], [1, 'b'], [0, 'c']);
      expect(pause).toHaveBeenCalledOnce();

      const batches = [createSlices(0, 'a', 'c'), createSlices(1, 'b')];
      const nextBatches = [createSlices(0, 'e'), createSlices(1, 'd')];

      await vi.waitFor(() => expect(siblings.map(({ events }) => events)).toEqual(batches.map((batch) => [batch])));

      const forwarded = firstSibling.createSlice(Role.Provider, 'forward');

      // The port is ordered: the receipt of the forwarded batch proves that the relay processed both acknowledgments.
      firstSibling.relay.port.postMessage(BATCH_RECEIVE_TAG);
      firstSibling.relay.port.postMessage(BATCH_RECEIVE_TAG);
      firstSibling.relay.port.postMessage(encode(forwarded));
      await vi.waitFor(() => expect(firstSibling.events).toEqual([batches[first], BATCH_RECEIVE_TAG]));
      expect(resume).not.toHaveBeenCalled();

      lastSibling.relay.port.postMessage(BATCH_RECEIVE_TAG);
      await vi.waitFor(() => {
        expect(firstSibling.events).toEqual([batches[first], BATCH_RECEIVE_TAG, nextBatches[first]]);
        expect(lastSibling.events).toEqual([batches[last], nextBatches[last]]);
      });
      expect(resume).toHaveBeenCalledOnce();
      expect(pause).toHaveBeenCalledTimes(2);
      expect(driver.take()).toEqual([forwarded]);
    } finally {
      dispose();
    }
  });

  it.each([
    { closed: 0, open: 1 },
    { closed: 1, open: 0 }
  ])('should keep the source paused for the sibling of a closed relay (closed: $closed)', async ({ closed, open }) => {
    const { driver, owner, resume, siblings, deliver, dispose } = attachSiblings();
    const closedSibling = siblings[closed]!;
    const openSibling = siblings[open]!;

    resume.mockImplementationOnce(() => deliver([closed, 'unrouted'], [open, 'next']));
    try {
      deliver([closed, 'ended'], [open, 'remaining']);
      closedSibling.relay.close(ErrorCode.Denial);
      await owner.transport.drain();
      expect(driver.take()).toEqual([
        {
          ...closedSibling.createSlice(Role.Provider, ''),
          frames: [{ kind: FrameKind.Close, reason: ErrorCode.Denial }]
        }
      ]);
      expect(resume).not.toHaveBeenCalled();

      openSibling.relay.port.postMessage(BATCH_RECEIVE_TAG);
      await vi.waitFor(() => {
        expect(closedSibling.events).toEqual([
          [closedSibling.createSlice(Role.Client, 'ended')],
          [PORT_DISCONNECT_TAG, ErrorCode.Denial]
        ]);
        expect(openSibling.events).toEqual([
          [openSibling.createSlice(Role.Client, 'remaining')],
          [openSibling.createSlice(Role.Client, 'next')]
        ]);
      });
      expect(resume).toHaveBeenCalledOnce();
      expect(driver.take()).toEqual([]);
    } finally {
      dispose();
    }
  });

  it('should resume the source once after unsubscribing while both siblings are pending', async () => {
    const { driver, owner, resume, siblings, deliver, dispose } = attachSiblings();
    const subscriptions: boolean[] = [];

    resume.mockImplementation(() => {
      subscriptions.push(driver.isOpen);
    });
    try {
      deliver([0, 'first'], [1, 'second']);
      expect(driver.isOpen).toBe(true);
      owner.dispose();
      expect(subscriptions).toEqual([false]);
      await vi.waitFor(() =>
        expect(siblings.map(({ events }) => events)).toEqual(
          ['first', 'second'].map((text, index) => [
            [siblings[index]!.createSlice(Role.Client, text)],
            [PORT_DISCONNECT_TAG, ErrorCode.ClosedChannel]
          ])
        )
      );
      expect(subscriptions).toEqual([false]);
      expect(driver.take()).toEqual([]);
    } finally {
      dispose();
    }
  });
});
