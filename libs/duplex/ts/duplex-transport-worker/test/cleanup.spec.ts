import { ErrorCode } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { defineObservation } from '@typeport/duplex-transport/observation';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { acceptScope, createHost } from './support/attach.js';
import { createFakeWorker } from './support/echo.js';
import { createRelays } from './support/relays.js';

describe('WorkerHost cleanup', () => {
  it.each(['factory', 'postMessage', 'close'])('should_finish_cleanup_after_a_%s_failure', async (step) => {
    const worker = createFakeWorker();
    const { relays, verifyReleased } = createRelays();
    const failure = new Error(step);
    const fail = () => {
      throw failure;
    };

    const closeFirst = vi.fn(() => {
      if (step === 'close') fail();
      throw new Error('channel close failed');
    });
    const closeSecond = vi.fn();
    let local: Transport | undefined;

    if (step === 'postMessage') vi.spyOn(worker, 'postMessage').mockImplementationOnce(fail);

    const create = () =>
      createHost(
        worker,
        {
          first: (transport) => {
            local = transport;

            return { close: closeFirst };
          },
          second: () => ({ close: closeSecond }),
          last: () => {
            if (step === 'factory') fail();

            return { close() {} };
          }
        },
        { ports: relays }
      );

    if (step === 'close') {
      const host = create();

      expect(() => host.close()).toThrow(failure);
      await expect(host.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
      expect(worker.terminationState).toBe(true);
      host.close();
    } else {
      expect(create).toThrow(failure);
    }

    await vi.waitFor(() => expect(local?.endReason).toBe(ErrorCode.ClosedChannel));

    expect(closeFirst).toHaveBeenCalledOnce();
    expect(closeSecond).toHaveBeenCalledWith(ErrorCode.ClosedChannel);
    expect(worker.listenerCount).toBe(0);
    verifyReleased();
  });

  it('should_preserve_the_scope_configuration_error_if_a_port_close_throws', async () => {
    const worker = createFakeWorker();
    const { port1, port2 } = new MessageChannel();
    const failure = new Error('configuration failed');
    const accepted = acceptScope(worker.scope, () => {
      throw failure;
    });
    const close = port1.close.bind(port1);
    const closeSecond = vi.spyOn(port2, 'close');

    vi.spyOn(port1, 'close').mockImplementationOnce(() => {
      close();
      throw new Error('close failed');
    });
    worker.scope.dispatchEvent(new MessageEvent('message', { data: Uint32Array.of(1), ports: [port1, port2] }));
    await expect(accepted).rejects.toBe(failure);
    expect(closeSecond).toHaveBeenCalledOnce();
  });

  it('should_keep_caller_ports_and_release_relays_when_transport_configuration_throws', async () => {
    const worker = createFakeWorker();
    const { relays, verifyReleased } = createRelays();
    const { port1, port2 } = new MessageChannel();
    const logging = defineObservation('events', () => {
      throw new RangeError('invalid log');
    });

    onTestFinished(() => {
      port1.close();
      port2.close();
    });
    expect(() =>
      createHost(
        worker,
        {},
        {
          ports: [...relays, { channelId: 3, port: port2 }],
          transport: { logging }
        }
      )
    ).toThrow(RangeError);
    expect(worker.postedMessages).toEqual([]);
    expect(worker.listenerCount).toBe(0);
    verifyReleased();

    const received = vi.fn();

    port1.onmessage = received;
    port2.postMessage('retained');
    await vi.waitFor(() => expect(received).toHaveBeenCalledOnce());
  });
});
