import { onTestFinished } from 'vitest';
import { Transport, type TransportOptions } from '@typeport/duplex-transport';
import { HttpDriver } from '@typeport/duplex-client-driver-http';

import type { Downstream, HttpOptions } from '../../src/index.js';
import { type Progress, UserChannel, UserRouter } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { startServer } from './server.js';

class NoteCollector extends UserRouter {
  readonly notes: string[] = [];

  override handleProgress(message: Progress): void {
    this.notes.push(message.note!);
  }
}

export async function calculate(
  downstream: Downstream,
  options?: Partial<HttpOptions>,
  clientOptions?: TransportOptions,
  fetchFunction?: typeof fetch
) {
  const { server, url } = await startServer(downstream, options);
  const collector = new NoteCollector();
  const owner = Transport.prepare(new HttpDriver({ url, downstream, fetch: fetchFunction }), clientOptions);
  const { transport } = owner;

  onTestFinished(() => owner.dispose());

  const user = new UserChannel(transport, { healthCheck: false, routers: [collector] });

  owner.start();

  return { server, transport, user, notes: collector.notes };
}
