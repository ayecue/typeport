import { spawn } from 'node:child_process';

import { ClientProcess } from '@typeport/duplex-client-driver-worker/process';
import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { defineObservation } from '@typeport/duplex-transport/observation';
import { expect, onTestFinished, vi } from 'vitest';

import { Shout } from '../../duplex-transport-worker/test/support/echo.client.generated.js';
import { childTest as it } from './support/fixtures.js';
import { openChannel, startChild } from './support/hosts.js';

it('should_exchange_messages_apart_from_the_output_of_the_child', async ({ bundle }) => {
  const lines: string[] = [];
  const host = ClientProcess.spawn({
    program: process.execPath,
    args: [bundle.resolve('child')],
    stderrTail: 6,
    handleStderrLine: (line) => lines.push(line)
  });
  const channel = openChannel(host);

  await expect(channel.send(new Shout({ text: 'x'.repeat(60_000) }))).resolves.toHaveLength(60_000);
  await vi.waitFor(() => expect(lines).toEqual(['ready', 'último']));
  // The last six bytes begin inside the "ú".
  expect(host.stderrTail).toBe('ltimo\n');
  expect(host.transport.driver.transport).toBe('stdio');
  expect(host.transport.driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);

  const exit = await host.stop();

  expect(exit).toEqual({ code: 0, signal: null, isKilled: false });
  await expect(channel.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
  await expect(host.stop()).resolves.toBe(exit);
});

it('should_kill_a_child_that_outlives_its_grace', async ({ bundle }) => {
  const host = startChild(bundle, '--stubborn');

  await openChannel(host).send(new Shout({ text: 'open' }));
  await expect(host.stop(50)).resolves.toEqual({ code: null, signal: 'SIGKILL', isKilled: true });
  expect(host.transport.endReason).toBe(ErrorCode.ConnectionLoss);
});

it('should_end_the_channel_if_the_child_dies', async ({ bundle }) => {
  const host = startChild(bundle);
  const channel = openChannel(host);

  await channel.send(new Shout({ text: 'open' }));
  process.kill(host.pid!, 'SIGTERM');
  await expect(channel.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
  await expect(host.exitEvent).resolves.toMatchObject({ signal: 'SIGTERM', isKilled: false });
});

it('should_report_a_program_that_cannot_start', async () => {
  const host = ClientProcess.spawn({ program: '/nonexistent/worker' });
  const channel = openChannel(host);

  await expect(channel.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
  await expect(host.exitEvent).resolves.toMatchObject({ code: null, error: { code: 'ENOENT' } });
});

it('should_leave_an_adopted_child_with_the_caller_if_the_setup_fails', async ({ bundle }) => {
  const child = spawn(process.execPath, [bundle.resolve('child')], { stdio: 'pipe' });

  onTestFinished(() => void child.kill('SIGKILL'));

  const logging = defineObservation('events', () => {
    throw new RangeError('invalid log');
  });

  expect(() => ClientProcess.adopt(child, { stderrTail: -1 })).toThrow(RangeError);
  expect(() => ClientProcess.adopt(child, { transport: { logging } })).toThrow(RangeError);

  const host = ClientProcess.adopt(child);

  await expect(openChannel(host).send(new Shout({ text: 'adopted' }))).resolves.toBe('adopted');
});
