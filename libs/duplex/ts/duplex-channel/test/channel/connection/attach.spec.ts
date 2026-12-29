import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode } from '@typeport/duplex-core';
import { Transport, type Receiver } from '@typeport/duplex-transport';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as login from '@typeport/duplex-test-support/fixtures/login.provider';
import {
  Adder,
  createMemoryTransport,
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('endpoint attachment and setup unwinding', () => {
  it('should handle a nested sibling attachment inside driver open without double opening', async () => {
    let transport!: Transport;
    let sibling: login.ServiceChannel | undefined;
    let openCalls = 0;

    class NestedAttachDriver extends MemoryDriver {
      override open(receiver: Receiver): () => void {
        openCalls++;

        const stop = super.open(receiver);

        sibling = new login.ServiceChannel(transport, NO_CHECKS);

        return stop;
      }
    }

    const driver = new NestedAttachDriver();

    transport = startTransport(driver);

    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS).use(new Adder());

    await waitForSettlement();

    expect(openCalls).toBe(1);
    expect(sibling).toBeDefined();

    const frames = driver.take().flatMap((batch) => batch.frames);

    expect(frames.filter((frame) => frame.kind === FrameKind.Listen)).toHaveLength(2);
    calculator.close();
    sibling!.close();
  });

  it('should dispose the returned subscription immediately on synchronous disconnect inside driver open', async () => {
    const dispose = vi.fn();

    class SyncDisconnectDriver extends MemoryDriver {
      override open(receiver: Receiver): () => void {
        const stop = super.open(receiver);

        receiver.handleDisconnect(ErrorCode.ConnectionLoss);

        return () => {
          dispose();
          stop();
        };
      }
    }

    const driver = new SyncDisconnectDriver();
    const transport = startTransport(driver);
    const channel = new client.UserChannel(transport, NO_CHECKS);

    expect(dispose).toHaveBeenCalledOnce();
    expect(channel.closeReason).toBe(ErrorCode.ConnectionLoss);
    await settle();
    await expect(channel.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
  });

  it('should unwind endpoint registration when driver open throws', async () => {
    let shouldFail = true;

    class FlakyOpenDriver extends MemoryDriver {
      override open(receiver: Receiver): () => void {
        if (shouldFail) throw new Error('open failed');

        return super.open(receiver);
      }
    }

    const driver = new FlakyOpenDriver();
    const transport = startTransport(driver);

    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow('open failed');
    expect(driver.isOpen).toBe(false);

    shouldFail = false;

    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);

    await settle();
    expect(driver.isOpen).toBe(true);
    calculator.close();
  });

  it('should unwind only the failing endpoint when defer throws with an existing sibling', async () => {
    const { driver, transport, scheduler } = createMemoryTransport();
    const sibling = new provider.CalculatorChannel(transport, NO_CHECKS).use(new Adder());

    await settle();
    driver.take();

    vi.spyOn(scheduler, 'defer').mockImplementationOnce(() => {
      throw new Error('defer failed');
    });

    expect(() => new login.ServiceChannel(transport, NO_CHECKS)).toThrow('defer failed');

    expect(sibling.closeReason).toBeUndefined();

    const recovered = new login.ServiceChannel(transport, NO_CHECKS);

    await settle();
    expect(recovered.closeReason).toBeUndefined();
    sibling.close();
    recovered.close();
  });
});
