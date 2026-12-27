import { fileURLToPath } from 'node:url';

import { PageServer } from '@typeport/duplex-test-support/harness/browser';
import { build, type Metafile } from 'esbuild';
import { chromium, type Browser } from 'playwright';

import type { BrowserFixtureReport, BrowserPortReport } from './reports.js';

const PAGE = fileURLToPath(new URL('./page.ts', import.meta.url));
const PLAIN_ENTRY = fileURLToPath(new URL('./plain-entry.ts', import.meta.url));

export interface BundleInspection {
  readonly inputs: string[];
  readonly text: string;
}

export async function bundleBrowserEntry(entry: string, globalName: string): Promise<BundleInspection> {
  const result = await build({
    entryPoints: [entry],
    bundle: true,
    format: 'iife',
    globalName,
    platform: 'browser',
    target: 'es2022',
    conditions: ['source'],
    metafile: true,
    write: false,
    logLevel: 'warning'
  });
  const metafile = result.metafile as Metafile;

  return { inputs: Object.keys(metafile.inputs), text: result.outputFiles[0]!.text };
}

export class SecurityBrowserSession {
  #pageServer: PageServer | undefined;
  #browser: Browser | undefined;
  #secureBundle: BundleInspection | undefined;
  #plainBundle: BundleInspection | undefined;

  async start(): Promise<void> {
    this.#plainBundle = await bundleBrowserEntry(PLAIN_ENTRY, 'plainEntry');
    this.#secureBundle = await bundleBrowserEntry(PAGE, 'securityPage');
    this.#pageServer = await PageServer.start(this.#secureBundle.text);
    this.#browser = await chromium.launch();
  }

  get plainBundle(): BundleInspection {
    if (this.#plainBundle === undefined) throw new Error('the session has not started');

    return this.#plainBundle;
  }

  get secureBundle(): BundleInspection {
    if (this.#secureBundle === undefined) throw new Error('the session has not started');

    return this.#secureBundle;
  }

  async runFixtureTrace(clientBatchHex: string, providerBatchHex: string): Promise<BrowserFixtureReport> {
    const page = await this.#requireBrowser().newPage();

    try {
      await page.goto(this.#requireServer().url);

      return await page.evaluate(
        ({ clientBatchHex, providerBatchHex }) => securityPage.runFixtureTrace(clientBatchHex, providerBatchHex),
        { clientBatchHex, providerBatchHex }
      );
    } finally {
      await page.close();
    }
  }

  async runPortExchange(): Promise<BrowserPortReport> {
    const page = await this.#requireBrowser().newPage();

    try {
      await page.goto(this.#requireServer().url);

      return await page.evaluate(() => securityPage.runPortExchange());
    } finally {
      await page.close();
    }
  }

  async runCrossRuntimeExchange(
    exchangeWithNode: (hex: string) => string | null
  ): Promise<{ readonly decrypted: string; readonly tamperedKind: number }> {
    const page = await this.#requireBrowser().newPage();

    try {
      await page.exposeFunction('exchangeWithNode', exchangeWithNode);
      await page.goto(this.#requireServer().url);

      return await page.evaluate(() => securityPage.runCrossRuntimeExchange(window.exchangeWithNode));
    } finally {
      await page.close();
    }
  }

  async close(): Promise<void> {
    await this.#browser?.close();
    await this.#pageServer?.close();
  }

  #requireServer(): PageServer {
    if (this.#pageServer === undefined) throw new Error('the session has not started');

    return this.#pageServer;
  }

  #requireBrowser(): Browser {
    if (this.#browser === undefined) throw new Error('the session has not started');

    return this.#browser;
  }
}

export const session = new SecurityBrowserSession();
