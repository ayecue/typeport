import { fileURLToPath } from 'node:url';

import { bundleBrowserScript, PageServer } from '@typeport/duplex-test-support/harness/browser';
import { chromium, type Browser } from 'playwright';

import { CalculatorExample } from './example.js';
import type { CalculationReport } from './page.js';

const PAGE = fileURLToPath(new URL('./page.ts', import.meta.url));

export class BrowserSession {
  #pageServer: PageServer | undefined;
  #browser: Browser | undefined;
  readonly #calculators: CalculatorExample[] = [];

  async start(): Promise<void> {
    const script = await bundleBrowserScript(PAGE, 'calculatorPage');

    this.#pageServer = await PageServer.start(script);
    this.#browser = await chromium.launch();
  }

  get origin(): string {
    return this.#startServer().origin;
  }

  async addInPage(url: string): Promise<bigint> {
    const page = await this.#startBrowser().newPage();

    try {
      await page.goto(this.#startServer().url);

      return await page.evaluate((destination) => calculatorPage.add(destination), url);
    } finally {
      await page.close();
    }
  }

  async calculateInPage(allowOrigin?: string): Promise<CalculationReport> {
    const calculator = await CalculatorExample.start(allowOrigin);

    this.#calculators.push(calculator);

    const page = await this.#startBrowser().newPage();

    try {
      await page.goto(this.#startServer().url);

      return await page.evaluate(({ url }) => calculatorPage.calculate(url), { url: calculator.url });
    } finally {
      await page.close();
    }
  }

  stopCalculators(): void {
    for (const calculator of this.#calculators.splice(0)) calculator.stop();
  }

  async close(): Promise<void> {
    await this.#browser?.close();
    await this.#pageServer?.close();
  }

  #startServer(): PageServer {
    if (this.#pageServer === undefined) throw new Error('the session has not started');

    return this.#pageServer;
  }

  #startBrowser(): Browser {
    if (this.#browser === undefined) throw new Error('the session has not started');

    return this.#browser;
  }
}

export const session = new BrowserSession();
