import { existsSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { join } from 'node:path';

import { repoRoot } from '../fixtures.mjs';
import { startProviderActor } from './actors.mjs';

const supportRequire = createRequire(join(repoRoot, 'libs/duplex/ts/duplex-test-support/package.json'));
const { build } = supportRequire('esbuild');
const { chromium } = supportRequire('playwright');

const PAGE_ENTRY = join(repoRoot, 'libs/duplex/ts/duplex-test-support/src/harness/browser-page.ts');
const VECTOR_PATH = join(repoRoot, 'tests/duplex/vectors/e2e.json');

export const BROWSER_PROVIDERS = ['rust', 'dotnet', 'ts'];

export const BROWSER_CASES = [
  {
    label: 'http-long-poll',
    transport: 'http-long-poll',
    providerArgs: ['provider', 'http', 'long-poll'],
    secure: false
  },
  {
    label: 'http-long-poll-noise',
    transport: 'http-long-poll',
    providerArgs: ['provider', 'http', 'long-poll', '--secure'],
    secure: true
  },
  { label: 'http-events', transport: 'http-events', providerArgs: ['provider', 'http', 'events'], secure: false },
  {
    label: 'http-events-noise',
    transport: 'http-events',
    providerArgs: ['provider', 'http', 'events', '--secure'],
    secure: true
  },
  { label: 'http-stream', transport: 'http-stream', providerArgs: ['provider', 'http', 'stream'], secure: false },
  {
    label: 'http-stream-noise',
    transport: 'http-stream',
    providerArgs: ['provider', 'http', 'stream', '--secure'],
    secure: true
  },
  { label: 'ws', transport: 'ws', providerArgs: ['provider', 'ws'], secure: false },
  { label: 'ws-noise', transport: 'ws', providerArgs: ['provider', 'ws', '--secure'], secure: true }
];

export function hasChromium() {
  try {
    return existsSync(chromium.executablePath());
  } catch {
    return false;
  }
}

export function createBrowserSession() {
  let server;
  let pageUrl;
  let browser;
  const vector = JSON.parse(readFileSync(VECTOR_PATH, 'utf8'));

  return {
    async start() {
      const bundle = await build({
        entryPoints: [PAGE_ENTRY],
        bundle: true,
        format: 'iife',
        globalName: 'duplexE2ePage',
        platform: 'browser',
        target: 'es2022',
        conditions: ['source'],
        write: false,
        logLevel: 'warning'
      });
      const script = bundle.outputFiles[0].text;

      server = createServer((request, response) => {
        if (request.url === '/page.js') {
          response.writeHead(200, { 'content-type': 'text/javascript' });
          response.end(script);

          return;
        }
        response.writeHead(200, { 'content-type': 'text/html' });
        response.end('<!doctype html><script src="/page.js"></script>');
      });

      await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
      pageUrl = `http://127.0.0.1:${server.address().port}/`;
      browser = await chromium.launch();
    },

    async runCase(provider, spec) {
      const providerActor = await startProviderActor(provider, spec.providerArgs);
      const page = await browser.newPage();

      try {
        await page.goto(pageUrl);
        await page.evaluate((payload) => globalThis.duplexE2ePage.runBrowserWorkload(payload), {
          transport: spec.transport,
          url: providerActor.endpoint,
          secure: spec.secure,
          vector
        });
      } catch (error) {
        throw new Error(`${error.message}\nProvider stderr:\n${providerActor.getStderr()}`);
      } finally {
        await page.close();
        await providerActor.stop();
      }
    },

    async close() {
      await browser?.close();
      if (server) await new Promise((resolve) => server.close(() => resolve()));
    }
  };
}
