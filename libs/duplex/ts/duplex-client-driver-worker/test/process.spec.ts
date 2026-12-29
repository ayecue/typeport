import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { defineObservation } from '@typeport/duplex-transport/observation';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { ClientProcess } from '../src/process.js';
import { ChildStdio, IDLE_CHILD, STDERR_CHILD, createPipeChild } from './support/process.js';

describe('ClientProcess', () => {
  it('should spawn a client stdio child and stop it gracefully once', async () => {
    const host = ClientProcess.spawn({ program: process.execPath, args: ['-e', IDLE_CHILD] });

    onTestFinished(() => host.dispose());

    expect(host.pid).toBeGreaterThan(0);
    expect(host.exit).toBeUndefined();
    expect(host.transport.driver.transport).toBe('stdio');
    expect(host.transport.driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);

    host.start();

    const exit = await host.stop();

    expect(exit).toEqual({ code: 0, signal: null, isKilled: false });
    expect(host.exit).toBe(exit);
    await expect(host.exitEvent).resolves.toBe(exit);
    await expect(host.stop()).resolves.toBe(exit);
  });

  it('should retain a UTF-8 boundary tail and report crlf and unterminated stderr lines', async () => {
    const lines: string[] = [];
    const host = ClientProcess.spawn({
      program: process.execPath,
      args: ['-e', STDERR_CHILD],
      stderrTail: 6,
      handleStderrLine: (line) => lines.push(line)
    });

    onTestFinished(() => host.dispose());
    host.start();

    await host.exitEvent;
    await vi.waitFor(() => expect(lines).toEqual(['alpha', 'último']));

    expect(host.stderrTail).toBe('ltimo');
  });

  it('should retain an empty stderr tail when limit is zero while still reporting lines', async () => {
    const lines: string[] = [];
    const host = ClientProcess.spawn({
      program: process.execPath,
      args: ['-e', STDERR_CHILD],
      stderrTail: 0,
      handleStderrLine: (line) => lines.push(line)
    });

    onTestFinished(() => host.dispose());
    host.start();

    await host.exitEvent;
    await vi.waitFor(() => expect(lines).toEqual(['alpha', 'último']));

    expect(host.stderrTail).toBe('');
  });

  it('should forward transport logger options for the stdio transport', async () => {
    const names: string[] = [];
    const logger = defineObservation('events', (_owner: object, name: string) => {
      names.push(name);

      return {
        createRoute: () => ({
          recordSessionActivation() {},
          recordSessionEnd() {},
          recordChannelClosure() {},
          recordHandshakeFailure() {},
          recordHandshakeRefusal() {},
          recordHealthDegradation() {},
          recordHealthRecovery() {}
        }),
        beginEnd() {},
        finishEnd() {}
      };
    });
    const host = ClientProcess.spawn({
      program: process.execPath,
      args: ['-e', IDLE_CHILD],
      transport: { logger }
    });

    onTestFinished(() => host.dispose());
    host.start();

    expect(names).toEqual(['stdio']);
    await expect(host.stop()).resolves.toMatchObject({ code: 0 });
  });

  it.each([
    [{ stderrTail: -1 }, 'stderrTail must be a non-negative integer, got -1'],
    [{ stderrTail: 1.5 }, 'stderrTail must be a non-negative integer, got 1.5'],
    [{ exitWait: -2 }, 'exitWait must be a non-negative integer, got -2']
  ] as const)('should reject invalid process limits on spawn with %s', (options, message) => {
    expect(() => ClientProcess.spawn({ program: process.execPath, args: ['-e', IDLE_CHILD], ...options })).toThrowError(
      new RangeError(message)
    );
  });

  it('should not kill an adopted child when limits or pipe checks fail', async () => {
    const child = createPipeChild();

    expect(() => ClientProcess.adopt(child, { stderrTail: -1 })).toThrowError(RangeError);
    expect(() => ClientProcess.adopt(child, { exitWait: -1 })).toThrowError(RangeError);
    expect(child.exitCode).toBeNull();

    const childProcess = createPipeChild('setTimeout(() => process.exit(0), 5000);', ChildStdio.Ignore);

    expect(() => ClientProcess.adopt(childProcess)).toThrowError(
      new TypeError("the worker's standard streams must be pipes")
    );
    expect(childProcess.exitCode).toBeNull();

    const host = ClientProcess.adopt(child);

    onTestFinished(() => host.dispose());
    host.start();

    await expect(host.stop()).resolves.toEqual({ code: 0, signal: null, isKilled: false });
  });

  it('should reject invalid grace without stopping the child and allow a later valid stop', async () => {
    const host = ClientProcess.spawn({ program: process.execPath, args: ['-e', IDLE_CHILD] });

    onTestFinished(() => host.dispose());
    host.start();

    await expect(host.stop(-1)).rejects.toThrowError(new RangeError('grace must be a non-negative integer, got -1'));
    await expect(host.stop(Number.NaN)).rejects.toThrowError(RangeError);
    expect(host.exit).toBeUndefined();

    await expect(host.stop()).resolves.toEqual({ code: 0, signal: null, isKilled: false });
    expect(host.exit).toBeDefined();
  });

  it('should adopt a running child and exchange stderr until exit', async () => {
    const script = String.raw`
      process.stderr.write("adopted-first\r\npartial");
      process.stdin.resume();
      process.stdin.on("end", () => process.stderr.write("\nlast-line\n"));
    `;
    const lines: string[] = [];
    const child = createPipeChild(script);
    const host = ClientProcess.adopt(child, {
      stderrTail: 10,
      handleStderrLine: (line) => lines.push(line)
    });

    onTestFinished(() => host.dispose());
    host.start();

    expect(host.pid).toBe(child.pid);
    expect(host.transport.driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);

    await vi.waitFor(() => {
      expect(lines).toEqual(['adopted-first']);
      expect(host.stderrTail).toBe('t\r\npartial');
    });

    await expect(host.stop()).resolves.toEqual({ code: 0, signal: null, isKilled: false });
    await vi.waitFor(() => expect(lines).toEqual(['adopted-first', 'partial', 'last-line']));

    expect(host.stderrTail).toBe('last-line\n');
  });

  it('should force kill a child ignoring stdin close via stop with zero grace', async () => {
    const script = String.raw`
      process.stdin.resume();
      process.stderr.write("ready\n");
      setInterval(() => {}, 1000);
    `;
    const lines: string[] = [];
    const host = ClientProcess.spawn({
      program: process.execPath,
      args: ['-e', script],
      handleStderrLine: (line) => lines.push(line)
    });

    onTestFinished(() => host.dispose());
    host.start();

    await vi.waitFor(() => expect(lines).toEqual(['ready']));
    expect(host.exit).toBeUndefined();

    const exit = await host.stop(0);

    expect(exit).toEqual({ code: null, signal: 'SIGKILL', isKilled: true });
    expect(host.exit).toBe(exit);
    await expect(host.exitEvent).resolves.toBe(exit);
    expect(host.transport.endReason).toBe(ErrorCode.ConnectionLoss);
    await expect(host.stop(0)).resolves.toBe(exit);
  });

  it('should report a program that cannot start as a failed spawn outcome', async () => {
    const program = `${process.execPath}.missing`;
    const host = ClientProcess.spawn({ program });

    onTestFinished(() => host.dispose());
    expect(host.pid).toBeUndefined();

    host.start();

    const exit = await host.exitEvent;

    expect(exit.code).toBeNull();
    expect(exit.signal).toBeNull();
    expect(exit.isKilled).toBe(false);
    expect(exit.error).toBeInstanceOf(Error);
    expect(exit.error).toMatchObject({ code: 'ENOENT' });
    expect(host.exit).toBe(exit);
    await vi.waitFor(() => expect(host.transport.endReason).toBe(ErrorCode.ConnectionLoss));
    await expect(host.stop()).resolves.toBe(exit);
  });

  it('should throw synchronously for an empty spawn program', () => {
    expect(() => ClientProcess.spawn({ program: '' })).toThrowError(TypeError);
  });
});
