import { spawn, type ChildProcess } from 'node:child_process';

import { ErrorCode } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { StreamDriver, type StreamAttachment } from '@typeport/duplex-transport-stream';

import { Cleanup } from '../cleanup.js';
import { ExitMonitor, type ProcessExit } from './host/exit.js';
import type { CommandOptions, ProcessOptions } from './host/options.js';
import { StderrReader } from './host/stderr.js';

const DEFAULT_STDERR_TAIL = 4096;
const DEFAULT_EXIT_WAIT = 2000;
const DEFAULT_STOP_GRACE = 5000;

/** Owns a child process and the transport over its standard streams, which is inert until `start`. */
export class ProcessHost {
  readonly transport: Transport;
  readonly #child: ChildProcess;
  readonly #monitor: ExitMonitor;
  readonly #stderr: StderrReader;
  readonly #owner: ReturnType<typeof Transport.prepare>;
  readonly #exitWait: number;

  private constructor(child: ChildProcess, attachments: readonly StreamAttachment[], options: ProcessOptions) {
    const { stderrTail = DEFAULT_STDERR_TAIL, handleStderrLine, exitWait = DEFAULT_EXIT_WAIT, transport } = options;
    const { stdin, stdout, stderr } = child;

    ProcessHost.#validateLimit('stderrTail', stderrTail);
    ProcessHost.#validateLimit('exitWait', exitWait);
    if (stdin === null || stdout === null) throw new TypeError("the worker's standard streams must be pipes");
    this.#owner = StreamDriver.createFromChild({ stdin, stdout }, attachments).prepare(transport);
    // A pipe can still fail after the transport has stopped listening.
    for (const pipe of [stdin, stdout]) pipe.on('error', () => {});
    this.transport = this.#owner.transport;
    this.#child = child;
    this.#exitWait = exitWait;
    this.#monitor = new ExitMonitor(child);
    this.#stderr = new StderrReader(stderr, stderrTail, handleStderrLine);
  }

  static spawn(options: CommandOptions, attachments: readonly StreamAttachment[]): ProcessHost {
    const { program, args = [], cwd, env } = options;
    const child = spawn(program, args, { cwd, env, stdio: 'pipe', windowsHide: true });

    try {
      return new ProcessHost(child, attachments, options);
    } catch (error) {
      // A failed spawn emits its error later, and nothing else listens for it.
      child.on('error', () => {});
      child.kill('SIGKILL');
      throw error;
    }
  }

  /** Takes over the child. If the setup fails, the child stays with the caller. */
  static adopt(
    child: ChildProcess,
    attachments: readonly StreamAttachment[],
    options: ProcessOptions = {}
  ): ProcessHost {
    return new ProcessHost(child, attachments, options);
  }

  static #validateLimit(name: string, value: number): void {
    if (Number.isSafeInteger(value) && value >= 0) return;
    throw new RangeError(`${name} must be a non-negative integer, got ${value}`);
  }

  get pid(): number | undefined {
    return this.#child.pid;
  }

  get stderrTail(): string {
    return this.#stderr.tail;
  }

  get exit(): ProcessExit | undefined {
    return this.#monitor.exit;
  }

  get exitEvent(): Promise<ProcessExit> {
    return this.#monitor.exitEvent;
  }

  start(): void {
    try {
      this.#owner.start();
    } catch (error) {
      new Cleanup().run(() => this.dispose());
      throw error;
    }
  }

  /** Closes the channels and the input of the worker, and kills it if it still runs after `grace` milliseconds. */
  async stop(grace = DEFAULT_STOP_GRACE): Promise<ProcessExit> {
    ProcessHost.#validateLimit('grace', grace);

    const deadline = this.#monitor.wait(grace);

    this.transport.closeAll(ErrorCode.ClosedChannel);
    // A disconnected transport still needs to release the child's input.
    await Promise.race([this.transport.drain().catch(() => {}), deadline]);
    this.#child.stdin?.end();

    const exit = await deadline;

    if (exit === undefined) return this.kill();
    this.#owner.dispose();

    return exit;
  }

  async kill(): Promise<ProcessExit> {
    this.dispose();

    const exit = await this.#monitor.wait(this.#exitWait);

    if (exit === undefined) throw new Error(`The process didn't exit within ${this.#exitWait} ms of its kill`);

    return exit;
  }

  dispose(): void {
    const cleanup = new Cleanup();

    cleanup.run(() => this.#owner.dispose());
    cleanup.run(() => this.#monitor.kill());
    cleanup.throwOnFailure();
  }
}
