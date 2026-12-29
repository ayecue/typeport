import { ErrorCode } from '@typeport/duplex-core';
import type { RelayTarget } from '@typeport/duplex-transport/relay';
import { describe, expect, it, vi } from 'vitest';

import { createShutdownProbe } from './support/shutdown.js';

describe('RelayShutdown', () => {
  it('should ignore finish before a request and still allow a later request', () => {
    const { shutdown, registration, port, target } = createShutdownProbe();

    shutdown.finish();

    expect(shutdown.isClosing).toBe(false);
    expect(registration.detach).not.toHaveBeenCalled();
    expect(target.close).not.toHaveBeenCalled();

    shutdown.request(ErrorCode.ClosedChannel, false);

    expect(shutdown.isClosing).toBe(true);
    expect(port.disconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.ClosedChannel);
    expect(registration.detach).toHaveBeenCalledOnce();
    expect(target.close).not.toHaveBeenCalled();
  });

  it('should close the target instead of detaching when a target is set', () => {
    const { shutdown, registration, port, target } = createShutdownProbe();

    shutdown.updateTarget(target as unknown as RelayTarget);
    shutdown.request(ErrorCode.Overload, false);

    expect(port.disconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Overload);
    expect(target.close).toHaveBeenCalledExactlyOnceWith(ErrorCode.Overload);
    expect(registration.detach).not.toHaveBeenCalled();

    shutdown.request(ErrorCode.Panic, false);
    shutdown.finish();

    expect(port.disconnect).toHaveBeenCalledOnce();
    expect(target.close).toHaveBeenCalledOnce();
    expect(registration.detach).not.toHaveBeenCalled();
  });

  it('should defer finish while forwarding and close once finished', () => {
    const { shutdown, registration, target } = createShutdownProbe();

    shutdown.updateTarget(target as unknown as RelayTarget);
    shutdown.request(ErrorCode.ConnectionLoss, true);

    expect(shutdown.isClosing).toBe(true);
    expect(target.close).not.toHaveBeenCalled();
    expect(registration.detach).not.toHaveBeenCalled();

    shutdown.request(ErrorCode.Busy, false);
    expect(shutdown.isClosing).toBe(true);

    shutdown.finish();
    shutdown.finish();

    expect(target.close).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss);
    expect(registration.detach).not.toHaveBeenCalled();
  });

  it('should detach on finish while forwarding when no target remains', () => {
    const { shutdown, registration, target } = createShutdownProbe();

    shutdown.updateTarget(target as unknown as RelayTarget);
    shutdown.request(ErrorCode.Busy, true);
    shutdown.updateTarget(undefined);
    shutdown.finish();

    expect(registration.detach).toHaveBeenCalledOnce();
    expect(target.close).not.toHaveBeenCalled();
  });

  it('should use the latest target set before finish', () => {
    const { shutdown, target } = createShutdownProbe();
    const replacement = { close: vi.fn() };

    shutdown.updateTarget(target as unknown as RelayTarget);
    shutdown.request(ErrorCode.Busy, true);
    shutdown.updateTarget(replacement as unknown as RelayTarget);
    shutdown.finish();

    expect(target.close).not.toHaveBeenCalled();
    expect(replacement.close).toHaveBeenCalledExactlyOnceWith(ErrorCode.Busy);
  });

  it.each([0, 17, -1, 1.5, Number.NaN, Number.POSITIVE_INFINITY])(
    'should reject invalid close reason %s without poisoning closing state',
    (reason) => {
      const { shutdown, port, registration } = createShutdownProbe();

      expect(() => shutdown.request(reason, false)).toThrowError(new TypeError('Invalid relay close'));
      expect(shutdown.isClosing).toBe(false);
      expect(port.disconnect).not.toHaveBeenCalled();
      expect(registration.detach).not.toHaveBeenCalled();

      shutdown.request(ErrorCode.Invalid, false);
      expect(shutdown.isClosing).toBe(true);
      expect(registration.detach).toHaveBeenCalledOnce();
    }
  );

  it('rejects a text close reason', () => {
    const { shutdown } = createShutdownProbe();

    expect(() => shutdown.request('Panic' as unknown as ErrorCode, false)).toThrowError(
      new TypeError('Invalid relay close')
    );
    expect(shutdown.isClosing).toBe(false);
  });

  it('should still finish on non forwarding requests when port disconnect throws', () => {
    const { shutdown, registration, port, target } = createShutdownProbe();
    const failure = new Error('disconnect failed');

    shutdown.updateTarget(target as unknown as RelayTarget);
    port.disconnect.mockImplementationOnce(() => {
      throw failure;
    });

    expect(() => shutdown.request(ErrorCode.Panic, false)).toThrow(failure);

    expect(shutdown.isClosing).toBe(true);
    expect(target.close).toHaveBeenCalledExactlyOnceWith(ErrorCode.Panic);
    expect(registration.detach).not.toHaveBeenCalled();

    shutdown.request(ErrorCode.Busy, false);
    expect(port.disconnect).toHaveBeenCalledOnce();
  });

  it('should defer forwarding requests until finish when port disconnect throws', () => {
    const { shutdown, registration, port } = createShutdownProbe();
    const failure = new Error('disconnect failed');

    port.disconnect.mockImplementationOnce(() => {
      throw failure;
    });

    expect(() => shutdown.request(ErrorCode.Timeout, true)).toThrow(failure);

    expect(shutdown.isClosing).toBe(true);
    expect(registration.detach).not.toHaveBeenCalled();

    shutdown.finish();
    expect(registration.detach).toHaveBeenCalledOnce();
  });

  it('should close the port once on remote disconnect without detaching or closing target', () => {
    const { shutdown, registration, port, target } = createShutdownProbe();

    shutdown.updateTarget(target as unknown as RelayTarget);
    shutdown.disconnect(ErrorCode.ConnectionLoss);

    expect(shutdown.isClosing).toBe(true);
    expect(port.disconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss);
    expect(registration.detach).not.toHaveBeenCalled();
    expect(target.close).not.toHaveBeenCalled();

    shutdown.request(ErrorCode.Busy, false);
    shutdown.finish();
    shutdown.disconnect(ErrorCode.Panic);

    expect(port.disconnect).toHaveBeenCalledOnce();
    expect(registration.detach).not.toHaveBeenCalled();
    expect(target.close).not.toHaveBeenCalled();
  });

  it('should mark disconnect closed before calling port disconnect even if it throws', () => {
    const { shutdown, port } = createShutdownProbe();
    const failure = new Error('port failed');

    port.disconnect.mockImplementationOnce(() => {
      throw failure;
    });

    expect(() => shutdown.disconnect(ErrorCode.ConnectionLoss)).toThrow(failure);
    expect(shutdown.isClosing).toBe(true);

    shutdown.disconnect(ErrorCode.Panic);
    expect(port.disconnect).toHaveBeenCalledOnce();
  });
});
