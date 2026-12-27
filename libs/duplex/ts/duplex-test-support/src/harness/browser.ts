import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { fileURLToPath } from 'node:url';

import { build } from 'esbuild';
import { chromium, type Browser } from 'playwright';

import type { BrowserWorkloadRequest } from './browser-page.js';

const DEFAULT_PAGE = fileURLToPath(new URL('./browser-page.ts', import.meta.url));

export class PageServer {
  private constructor(
    private readonly server: Server,
    readonly url: string
  ) {}

  static async start(script: string): Promise<PageServer> {
    const server = createServer((request, response) => {
      if (request.url === '/page.js') {
        response.writeHead(200, { 'content-type': 'text/javascript' });
        response.end(script);

        return;
      }

      response.writeHead(200, { 'content-type': 'text/html' });
      response.end('<!doctype html><script src="/page.js"></script>');
    });

    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));

    const { port } = server.address() as AddressInfo;

    return new PageServer(server, `http://127.0.0.1:${port}/`);
  }

  get origin(): string {
    return new URL(this.url).origin;
  }

  close(): Promise<void> {
    return new Promise((resolve) => this.server.close(() => resolve()));
  }
}

export async function bundleBrowserScript(entryPoint: string, globalName: string): Promise<string> {
  const result = await build({
    entryPoints: [entryPoint],
    bundle: true,
    format: 'iife',
    globalName,
    platform: 'browser',
    target: 'es2022',
    conditions: ['source'],
    write: false,
    logLevel: 'warning'
  });

  return result.outputFiles[0]!.text;
}

interface DuplexPageGlobal {
  addOverWebSocket(url: string): Promise<bigint>;
  runBrowserWorkload(request: BrowserWorkloadRequest): Promise<void>;
}

export class BrowserHost {
  #pageServer: PageServer | undefined;
  #browser: Browser | undefined;

  async start(entryPoint = DEFAULT_PAGE, globalName = 'duplexE2ePage'): Promise<void> {
    const script = await bundleBrowserScript(entryPoint, globalName);

    this.#pageServer = await PageServer.start(script);
    this.#browser = await chromium.launch();
  }

  get origin(): string {
    return this.#requireServer().origin;
  }

  async addInPage(url: string): Promise<bigint> {
    const page = await this.#requireBrowser().newPage();

    try {
      await page.goto(this.#requireServer().url);

      return await page.evaluate(
        (destination) =>
          (globalThis as unknown as { duplexE2ePage: DuplexPageGlobal }).duplexE2ePage.addOverWebSocket(destination),
        url
      );
    } finally {
      await page.close();
    }
  }

  async runWorkloadInPage(request: BrowserWorkloadRequest): Promise<void> {
    const page = await this.#requireBrowser().newPage();

    try {
      await page.goto(this.#requireServer().url);
      await page.evaluate(
        (payload) =>
          (globalThis as unknown as { duplexE2ePage: DuplexPageGlobal }).duplexE2ePage.runBrowserWorkload(payload),
        request
      );
    } finally {
      await page.close();
    }
  }

  async close(): Promise<void> {
    await this.#browser?.close();
    await this.#pageServer?.close();
  }

  #requireServer(): PageServer {
    if (this.#pageServer === undefined) throw new Error('the browser host has not started');

    return this.#pageServer;
  }

  #requireBrowser(): Browser {
    if (this.#browser === undefined) throw new Error('the browser host has not started');

    return this.#browser;
  }
}
