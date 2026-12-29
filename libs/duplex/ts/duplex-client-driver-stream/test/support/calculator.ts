import { spawn, type ChildProcessByStdio } from 'node:child_process';
import { join } from 'node:path';
import type { Readable, Writable } from 'node:stream';

import { inject } from 'vitest';

import { ClientStreamDriver } from '../../src/index.js';
import { Progress, UserChannel, UserRouter } from '@typeport/duplex-test-support/fixtures/calculator.client';

export const EXAMPLE = 'stdio-calculator';

export const BUILD_TIMEOUT = 600_000;

export type CalculatorProcess = ChildProcessByStdio<Writable, Readable, null>;

export class Confirmer extends UserRouter {
  readonly notes: string[] = [];
  #resolveNote: (() => void) | undefined;

  constructor(readonly confirm: boolean) {
    super();
  }

  override handleConfirm(): boolean {
    return this.confirm;
  }

  override handleProgress(message: Progress): void {
    if (typeof message.note === 'string') this.notes.push(message.note);
    this.#resolveNote?.();
  }

  waitForNote(): Promise<void> {
    return new Promise((resolve) => {
      this.#resolveNote = resolve;
    });
  }
}

export const calculators: CalculatorProcess[] = [];

export function resolveExamplePath(): string {
  const target = process.env.CARGO_TARGET_DIR ?? inject('target');

  return join(target, 'debug', 'examples', EXAMPLE);
}

export function calculate(confirm = true): { user: UserChannel; confirmer: Confirmer; calculator: CalculatorProcess } {
  const calculator = spawn(resolveExamplePath(), [], { stdio: ['pipe', 'pipe', 'inherit'] });

  calculators.push(calculator);

  const confirmer = new Confirmer(confirm);
  const owner = ClientStreamDriver.adoptChild(calculator);
  const user = new UserChannel(owner.transport, {
    healthCheck: false,
    routers: [confirmer]
  });

  owner.start();
  calculator.once('close', () => owner.dispose());

  return { user, confirmer, calculator };
}
