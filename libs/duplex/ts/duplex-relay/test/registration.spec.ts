import { ErrorCode, Role } from '@typeport/duplex-core';
import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { Submission, type Transport } from '@typeport/duplex-transport';
import { RelayRegistration, type RelayTarget } from '@typeport/duplex-transport/relay';
import { describe, afterEach, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ack, CHANNEL, CONNECTION, createBatch, logFrame } from '@typeport/duplex-test-support/harness/channel';
import { encode } from '@typeport/duplex-test-support/harness/frames';
import { Relay } from '../src/index.js';
import { createListener, createRegistration } from './support/registration.js';

describe('relay registration', () => {
  afterEach(() => vi.restoreAllMocks());

  it('should reject forged and inactive registrations and wrong routes', async () => {
    const { owner, driver, registration, transport, listener, batch } = createRegistration();
    const forged = Object.create(RelayRegistration.prototype) as RelayRegistration;

    expect(() => Relay.attach(Object.create(transport) as Transport, CHANNEL, Role.Client)).toThrow(TypeError);
    expect(() => registration.forward(batch)).toThrow(TypeError);
    expect(() => registration.start(listener)).toThrow(TypeError);
    expect(() => Relay.attach(transport, CHANNEL, Role.Provider)).toThrow(TypeError);
    owner.start();
    expect(() => forged.forward(batch)).toThrow(TypeError);
    expect(() => forged.detach()).toThrow(TypeError);
    expect(Object.keys(registration)).toEqual([]);
    expect(transport).not.toHaveProperty('relay');
    registration.forward(encode(createBatch(Role.Client, CONNECTION, logFrame('other role'))));
    registration.forward(
      encode({ ...createBatch(Role.Provider, CONNECTION, logFrame('other channel')), channel: CHANNEL + 1 })
    );
    await transport.drain();
    expect(driver.take()).toEqual([]);
    expect(listener.completeWrite).toHaveBeenCalledTimes(2);
    owner.dispose();
  });

  it('should cancel a reserved batch and revoke the old handle before reuse', async () => {
    const { owner, driver, registration, transport, batch, listener: first } = createRegistration();
    const metrics = getTransportMetrics(transport)!;
    const targets: RelayTarget[] = [];

    first.updateTarget = (target) => {
      if (!target) return;
      targets.push(target);
    };

    owner.start();
    driver.queuedBytes = (16 << 20) - 1;
    registration.forward(batch);
    expect(metrics.read().reservedBytes).toBe(batch.byteLength);
    expect(() => registration.forward(batch)).toThrow(TypeError);
    registration.detach();
    expect(metrics.read().reservedBytes).toBe(0);

    const replacement = new RelayRegistration(transport, CHANNEL, Role.Provider);
    const listener = createListener();

    replacement.start(listener);
    registration.detach();
    expect(() => registration.forward(batch)).toThrow(TypeError);
    expect(() => targets[0]!.close(ErrorCode.Panic)).toThrow('expired');
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await transport.drain();
    expect(driver.take()).toEqual([]);
    replacement.forward(batch);
    await transport.drain();
    expect(driver.take()).toHaveLength(1);
    expect(listener.completeWrite).toHaveBeenCalledOnce();
    owner.dispose();
  });

  it('should cancel during a capacity probe without installing a stale reservation', async () => {
    const { owner, driver, registration, transport, batch } = createRegistration();

    owner.start();
    vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
      registration.detach();

      return (16 << 20) - 1;
    });
    registration.forward(batch);
    await transport.drain();
    expect(driver.take()).toEqual([]);
    expect(getTransportMetrics(transport)!.read()).toMatchObject({ reservedBytes: 0, attachedChannels: 0 });
    owner.dispose();
  });

  it('should retain only the validated input while waiting for credit', async () => {
    const { owner, driver, registration, transport, batch } = createRegistration();

    owner.start();
    driver.queuedBytes = 16 << 20;
    registration.forward(batch);
    batch.fill(0);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await transport.drain();
    expect(driver.take()).toEqual([createBatch(Role.Provider, CONNECTION, { kind: FrameKind.Ping })]);
    owner.dispose();
  });

  it('should ignore late receipts after detach and reuse', async () => {
    const { owner, driver, registration, transport, listener, batch } = createRegistration();

    owner.start();
    vi.spyOn(driver, 'submit').mockReturnValue(Submission.PENDING);
    registration.forward(batch);

    const drain = transport.drain();

    registration.detach();

    const next = new RelayRegistration(transport, CHANNEL, Role.Provider);
    const replacement = createListener();

    next.start(replacement);
    next.forward(batch);
    driver.completeWrite(1);
    driver.completeWrite(1);
    expect(listener.completeWrite).not.toHaveBeenCalled();
    expect(replacement.completeWrite).not.toHaveBeenCalled();
    driver.completeWrite(2);
    await drain;
    expect(replacement.completeWrite).toHaveBeenCalledOnce();
    owner.dispose();
  });

  it('should scope read receipts to the paused batch even during startup', () => {
    const { owner, driver, registration, transport, listener } = createRegistration();
    const open = driver.open.bind(driver);
    const resume = vi.spyOn(driver, 'resume');
    const receipts: (() => void)[] = [];

    listener.receive = (_bytes, acknowledge) => receipts.push(acknowledge);
    vi.spyOn(driver, 'open').mockImplementation((receiver) => {
      const unsubscribe = open(receiver);

      driver.deliver(Role.Provider, CONNECTION, logFrame('startup'));
      expect(listener.activate).not.toHaveBeenCalled();

      return unsubscribe;
    });
    owner.start();
    expect(listener.activate).toHaveBeenCalledOnce();
    receipts[0]!();
    driver.deliver(Role.Provider, CONNECTION, logFrame('later'));
    receipts[0]!();
    expect(resume).toHaveBeenCalledOnce();
    registration.detach();
    receipts[1]!();
    expect(resume).toHaveBeenCalledTimes(2);
    expect(getTransportMetrics(transport)!.read().readPauseActive).toBe(false);
    owner.dispose();
  });

  it('should release the route and pause when the receiver throws', () => {
    const { owner, driver, transport, listener } = createRegistration();

    listener.receive = () => {
      throw new Error('receiver failed');
    };

    owner.start();
    expect(() => driver.deliver(Role.Provider, CONNECTION, logFrame('first'))).toThrow('receiver failed');
    expect(getTransportMetrics(transport)!.read()).toMatchObject({ attachedChannels: 0, readPauseActive: false });
    owner.dispose();
  });

  it('should revoke a close target on matching close even if the next ack reuses the connection', async () => {
    const { owner, driver, registration, transport, listener } = createRegistration();
    const targets: (RelayTarget | undefined)[] = [];
    const open = encode(createBatch(Role.Provider, 0, ack()));
    const close = { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel } as const;

    listener.updateTarget = (target) => targets.push(target);
    owner.start();
    registration.forward(open);
    await transport.drain();
    registration.forward(encode(createBatch(Role.Provider, CONNECTION + 1, close)));
    await transport.drain();
    expect(targets).toHaveLength(1);
    registration.forward(encode(createBatch(Role.Provider, CONNECTION, close)));
    await transport.drain();
    expect(targets[1]).toBeUndefined();
    registration.forward(open);
    await transport.drain();
    driver.take();
    expect(() => targets[0]!.close(ErrorCode.Panic)).toThrow('expired');
    expect(() => ({ ...targets[2]! }).close(ErrorCode.Panic)).toThrow('expired');
    targets[2]!.close(ErrorCode.Panic);
    await transport.drain();
    expect(driver.take()).toEqual([
      createBatch(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.Panic })
    ]);
    owner.dispose();
  });
});
