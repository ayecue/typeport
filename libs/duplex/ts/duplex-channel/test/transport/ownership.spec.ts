import { startTransport } from '../support/transport.js';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ErrorCode } from '@typeport/duplex-core';
import { type Receiver, type SecurityFactory, type TransportOptions } from '@typeport/duplex-transport';
import * as provider from '../calculator.provider.generated.js';
import { NO_CHECKS, restoreMocksAndTimers, settle, zeroRandomValues } from '../support/channel.js';
import { IdleDriver, ReentrantDriver } from '../support/startup.js';
import { captureReportedErrors } from '../../../duplex-transport/test/support/reported-errors.js';
import { tryCreateTransport } from '../support/transport/drivers.js';
import { HandshakeSession } from '../support/transport/handshake.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('driver ownership during construction', () => {
  it('should_release_the_driver_even_if_resuming_reads_at_shutdown_throws', () => {
    const driver = new IdleDriver();
    const transport = startTransport(driver);
    const failure = new Error('resume failed');
    let replacement: unknown;

    vi.spyOn(driver, 'resume').mockImplementationOnce(() => {
      expect(driver.subscriptionCount).toBe(0);
      replacement = tryCreateTransport(driver);
      throw failure;
    });
    transport.pauseReading();
    expect(() => driver.disconnect()).toThrow(failure);
    expect(replacement).toBeInstanceOf(TypeError);
    expect(startTransport(driver).endReason).toBeUndefined();
  });

  it('should_fail_closed_when_the_security_factory_creates_a_second_transport', () => {
    const driver = new ReentrantDriver();
    const security: SecurityFactory = {
      level: 'encrypted',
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

  it.each(['security', 'scheduler', 'metrics', 'logging'] as const)(
    'should_own_the_driver_while_the_%s_option_is_read',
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

  it('should_own_the_driver_while_the_security_level_is_read', () => {
    const driver = new ReentrantDriver();
    const nested: unknown[] = [];
    const transport = startTransport(driver, {
      security: {
        get level(): 'encrypted' {
          nested.push(tryCreateTransport(driver));

          return 'encrypted';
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

  it('should_release_the_driver_when_reading_an_option_throws', () => {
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
  it('should_ignore_the_driver_callbacks_of_a_failed_transport', () => {
    const driver = new IdleDriver();
    let staleReceiver!: Receiver;

    driver.handleOpen = (receiver) => (staleReceiver = receiver);
    driver.open = vi.fn(driver.open.bind(driver)).mockImplementationOnce((receiver) => {
      staleReceiver = receiver;
      throw new Error('open failed');
    });

    const security: SecurityFactory = {
      level: 'encrypted',
      signsBatches: false,
      batchOverhead: 0,
      createSession: () => new HandshakeSession()
    };

    expect(() => startTransport(driver, { security })).toThrow('open failed');
    staleReceiver.receive(Uint8Array.of(1));
    expect(driver.postedBatches).toEqual([]);
  });

  it('should_keep_the_startup_error_when_closing_the_subscription_also_fails', () => {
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
  it('should_own_the_driver_until_an_interrupted_open_returns', () => {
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

  it('should_close_every_channel_when_the_subscription_fails_to_close', async () => {
    const driver = new ReentrantDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);

    await settle();
    driver.handleClose = () => {
      throw new Error('close failed');
    };

    expect(() => driver.disconnect()).toThrow('close failed');
    await expect(calculator.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)?.read().state).toBe('ended');
    expect(startTransport(driver).endReason).toBeUndefined();
  });

  it('should_close_a_channel_when_the_driver_fails_to_become_idle', async () => {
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
