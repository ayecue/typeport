import { once } from 'node:events';
import { createServer, type RequestListener, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { fileURLToPath } from 'node:url';

import { build } from 'esbuild';
import { chromium, type Browser } from 'playwright';
import { test } from 'vitest';

import { HttpHandler, type Downstream } from '../../src/index.js';
import { serveCalculator } from './calculator.js';

class BrowserSession {
  readonly #servers: Server[] = [];
  #browser!: Browser;
  pageUrl!: string;

  async #listen(listener: RequestListener): Promise<string> {
    const server = createServer(listener).listen(0, '127.0.0.1');

    this.#servers.push(server);
    await once(server, 'listening');

    return `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  }

  async start(): Promise<void> {
    const { outputFiles } = await build({
      entryPoints: [fileURLToPath(new URL('./page.ts', import.meta.url))],
      bundle: true,
      format: 'iife',
      globalName: 'calculatorPage',
      platform: 'browser',
      target: 'es2022',
      conditions: ['source'],
      write: false,
      logLevel: 'warning'
    });

    this.pageUrl = await this.#listen((request, response) => {
      const isScript = request.url === '/page.js';

      response.writeHead(200, { 'content-type': isScript ? 'text/javascript' : 'text/html' });
      response.end(isScript ? outputFiles[0]!.text : '<!doctype html><script src="/page.js"></script>');
    });
    this.#browser = await chromium.launch();
  }

  async close(): Promise<void> {
    await this.#browser?.close();
    for (const server of this.#servers) {
      server.close();
      server.closeAllConnections();
    }
  }

  async addInPage(downstream: Downstream, allowOrigin?: string) {
    const methods: string[] = [];
    const handler = new HttpHandler({ downstream, configure: serveCalculator, allowOrigin });
    const origin = await this.#listen((request, response) => {
      methods.push(request.method!);
      handler.handle(request, response);
    });
    const page = await this.#browser.newPage();

    try {
      await page.goto(this.pageUrl);

      const result = await page.evaluate(({ url, downstream }) => calculatorPage.add(url, downstream, 10), {
        url: `${origin}/duplex`,
        downstream
      });

      return { result, methods };
    } finally {
      await page.close();
      handler.close();
    }
  }
}

export const it = test.extend('session', { scope: 'file' }, () => new BrowserSession());

it.beforeAll(({ session }) => session.start(), 60_000);
it.afterAll(({ session }) => session.close());
