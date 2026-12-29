import { spawn } from 'node:child_process';

import { ClientProcess } from '@typeport/duplex-client-driver-worker/process';
import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { defineObservation } from '@typeport/duplex-transport/observation';
import { describe, expect, onTestFinished, vi } from 'vitest';

import { Shout } from '@typeport/duplex-test-support/fixtures/echo.client';
import { ProviderProcess } from '../src/process.js';
import { childTest as it } from './support/fixtures.js';
import { openChannel, startChild } from './support/hosts.js';
import { serveEcho } from './support/service.js';

describe('provider process', () => {
  it('should serve a client process from a provider host', async ({ bundle }) => {
    const lines: string[] = [];
    const host = ProviderProcess.spawn({
      program: process.execPath,
      args: [bundle.resolve('client-process')],
      handleStderrLine: (line) => lines.push(line)
    });

    onTestFinished(() => host.dispose());
    expect(host.transport.driver.capabilities).toBe(Capabilities.PROVIDER | Capabilities.PERSISTENT);

    const recorder = serveEcho(host.transport);

    host.start();
    await vi.waitFor(() => expect(lines).toEqual(['from client']));
    expect(recorder.texts).toEqual(['from client']);
    await expect(host.stop()).resolves.toEqual({ code: 0, signal: null, isKilled: false });
  });

  it('should restore the child console and rethrow a client setup failure', async ({ bundle }) => {
    const child = spawn(process.execPath, [bundle.resolve('client-process'), '--fail-setup'], { stdio: 'pipe' });
    const host = ProviderProcess.adopt(child);

    onTestFinished(() => host.dispose());
    host.start();

    const exit = await host.exitEvent;

    expect(exit, host.stderrTail).toEqual({ code: 0, signal: null, isKilled: false });
  });

  it('should exchange messages apart from the output of the child', async ({ bundle }) => {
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

  it('should kill a child that outlives its grace', async ({ bundle }) => {
    const host = startChild(bundle, '--stubborn');

    await openChannel(host).send(new Shout({ text: 'open' }));
    await expect(host.stop(50)).resolves.toEqual({ code: null, signal: 'SIGKILL', isKilled: true });
    expect(host.transport.endReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should end the channel if the child dies', async ({ bundle }) => {
    const host = startChild(bundle);
    const channel = openChannel(host);

    await channel.send(new Shout({ text: 'open' }));
    process.kill(host.pid!, 'SIGTERM');
    await expect(channel.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    // Windows has no signals: the child ends with exit code 1.
    await expect(host.exitEvent).resolves.toEqual(
      process.platform === 'win32'
        ? { code: 1, signal: null, isKilled: false }
        : { code: null, signal: 'SIGTERM', isKilled: false }
    );
  });

  it('should report a program that cannot start', async () => {
    const host = ClientProcess.spawn({ program: '/nonexistent/worker' });
    const channel = openChannel(host);

    await expect(channel.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    await expect(host.exitEvent).resolves.toMatchObject({ code: null, error: { code: 'ENOENT' } });
  });

  it('should leave an adopted child with the caller if the setup fails', async ({ bundle }) => {
    const child = spawn(process.execPath, [bundle.resolve('child')], { stdio: 'pipe' });

    onTestFinished(() => void child.kill('SIGKILL'));

    const logger = defineObservation('events', () => {
      throw new RangeError('invalid log');
    });

    expect(() => ClientProcess.adopt(child, { stderrTail: -1 })).toThrow(RangeError);
    expect(() => ClientProcess.adopt(child, { transport: { logger } })).toThrow(RangeError);

    const host = ClientProcess.adopt(child);

    await expect(openChannel(host).send(new Shout({ text: 'adopted' }))).resolves.toBe('adopted');
  });
});
