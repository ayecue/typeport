import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { SampleState, collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { SecurityLevel, ErrorCode } from '@typeport/duplex-core';
import { type Receiver, type SecurityFactory, type TransportOptions } from '@typeport/duplex-transport';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { IdleDriver, ReentrantDriver } from '../support/startup.js';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';
import { tryCreateTransport } from '../support/transport/drivers.js';
import { HandshakeSession } from '../support/transport/handshake.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('driver ownership during construction', () => {
  it('should release the driver even if resuming reads at shutdown throws', () => {
    const driver = new IdleDriver();
    const transport = startTransport(driver);
    const failure = new Error('resume failed');
    let replacement: unknown;

    vi.spyOn(driver, 'resume').mockImplementationOnce(() => {
      expect(driver.subscriptionCount).toBe(0);
      replacement = tryCreateTransport(driver);
      throw failure;
    });
    transport.pause();
    expect(() => driver.disconnect()).toThrow(failure);
    expect(replacement).toBeInstanceOf(TypeError);
    expect(startTransport(driver).endReason).toBeUndefined();
  });

  it('should fail closed when the security factory creates a second transport', () => {
    const driver = new ReentrantDriver();
    const security: SecurityFactory = {
      level: SecurityLevel.Encrypted,
      signsBatches: false,
      batchOverhead: 0,
      createSession: () => {
        startTransport(driver);

        return new HandshakeSession();
      }
    };
    const transport = startTransport(driver, { security });

    expect(transport.endReason).toBe(ErrorCode.Insecure);
    expect(driver.openCount).toBe(0);
    expect(driver.postedBatches).toEqual([]);
    expect(startTransport(driver).endReason).toBeUndefined();
  });

  it.each(['security', 'scheduler', 'metrics', 'logger'] as const)(
    'should own the driver while the %s option is read',
    (name) => {
      const driver = new ReentrantDriver();
      const nested: unknown[] = [];
      const options: TransportOptions = {
        get [name](): undefined {
          nested.push(tryCreateTransport(driver));

          return undefined;
        }
      };
      const transport = startTransport(driver, options);

      expect(nested.length).toBeGreaterThan(0);
      for (const result of nested) expect(result).toBeInstanceOf(TypeError);
      expect(transport.endReason).toBeUndefined();
      expect(() => startTransport(driver)).toThrow(TypeError);
    }
  );

  it('should own the driver while the security level is read', () => {
    const driver = new ReentrantDriver();
    const nested: unknown[] = [];
    const transport = startTransport(driver, {
      security: {
        get level(): SecurityLevel.Encrypted {
          nested.push(tryCreateTransport(driver));

          return SecurityLevel.Encrypted;
        },
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => new HandshakeSession()
      }
    });

    expect(nested).toEqual([expect.any(TypeError)]);
    expect(transport.endReason).toBeUndefined();
    expect(driver.subscriptionCount).toBe(1);
  });

  it('should release the driver when reading an option throws', () => {
    const driver = new ReentrantDriver();
    const options: TransportOptions = {
      get scheduler(): never {
        throw new Error('option failed');
      }
    };

    expect(() => startTransport(driver, options)).toThrow('option failed');
    expect(startTransport(driver).endReason).toBeUndefined();
  });
});

describe('driver ownership after a failed startup', () => {
  it('should ignore the driver callbacks of a failed transport', () => {
    const driver = new IdleDriver();
    let staleReceiver!: Receiver;

    driver.handleOpen = (receiver) => (staleReceiver = receiver);
    driver.open = vi.fn(driver.open.bind(driver)).mockImplementationOnce((receiver) => {
      staleReceiver = receiver;
      throw new Error('open failed');
    });

    const security: SecurityFactory = {
      level: SecurityLevel.Encrypted,
      signsBatches: false,
      batchOverhead: 0,
      createSession: () => new HandshakeSession()
    };

    expect(() => startTransport(driver, { security })).toThrow('open failed');
    staleReceiver.receive(Uint8Array.of(1));
    expect(driver.postedBatches).toEqual([]);
  });

  it('should keep the startup error when closing the subscription also fails', () => {
    const driver = new IdleDriver();
    const closeFailure = new Error('close failed');
    const { emit } = captureReportedErrors(closeFailure);

    driver.handleIdle = () => {
      throw new Error('idle failed');
    };

    driver.handleClose = () => {
      throw closeFailure;
    };

    expect(() => startTransport(driver)).toThrow('idle failed');
    expect(emit).toHaveBeenCalledWith('uncaughtException', closeFailure, 'uncaughtException');
    driver.handleIdle = undefined;
    expect(startTransport(driver).endReason).toBeUndefined();
  });
});

describe('driver ownership during teardown', () => {
  it('should own the driver until an interrupted open returns', () => {
    const driver = new ReentrantDriver();
    const nested: unknown[] = [];
    const transport = startTransport(driver);

    driver.handleOpen = (receiver) => {
      receiver.handleDisconnect(ErrorCode.ConnectionLoss);
      nested.push(tryCreateTransport(driver));
    };

    driver.handleClose = () => nested.push(tryCreateTransport(driver));

    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);

    expect(calculator.closeReason).toBe(ErrorCode.ConnectionLoss);
    expect(nested).toEqual([expect.any(TypeError), expect.any(TypeError)]);
    expect(driver.subscriptionCount).toBe(0);
    driver.handleOpen = undefined;
    expect(startTransport(driver).endReason).toBeUndefined();
  });

  it('should close every channel when the subscription fails to close', async () => {
    const driver = new ReentrantDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);

    await settle();
    driver.handleClose = () => {
      throw new Error('close failed');
    };

    expect(() => driver.disconnect()).toThrow('close failed');
    await expect(calculator.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)?.read().state).toBe(SampleState.End);
    expect(startTransport(driver).endReason).toBeUndefined();
  });

  it('should close a channel when the driver fails to become idle', async () => {
    const driver = new IdleDriver();
    const transport = startTransport(driver);
    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);
    const failure = new Error('idle failed');
    const { emit } = captureReportedErrors(failure);

    await settle();
    driver.handleIdle = (idle) => {
      if (idle) throw failure;
    };

    calculator.close();
    await expect(calculator.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
    expect(emit).toHaveBeenCalledWith('uncaughtException', failure, 'uncaughtException');
    expect(driver.subscriptionCount).toBe(1);
    expect(() => startTransport(driver)).toThrow(TypeError);
  });
});
