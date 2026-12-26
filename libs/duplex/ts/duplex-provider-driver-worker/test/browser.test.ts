import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';

import { chromium } from 'playwright';
import { expect, it, onTestFinished } from 'vitest';

import { bundleForBrowser } from './support/bundle.js';
import { EXPECTED_REPORT } from './support/scenario.js';

it('should_serve_a_page_from_a_worker_in_chromium', async () => {
  const scripts = new Map([
    ['/page.js', await bundleForBrowser('page', 'workerPage')],
    ['/worker.js', await bundleForBrowser('browser-worker')]
  ]);
  const server = createServer(({ url }, response) => {
    const script = scripts.get(url!);

    response.setHeader('content-type', script === undefined ? 'text/html' : 'text/javascript');
    response.end(script ?? '<!doctype html><script src="/page.js"></script>');
  });

  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  onTestFinished(() => void server.close());

  const browser = await chromium.launch();

  onTestFinished(() => browser.close());

  const page = await browser.newPage();

  await page.goto(`http://127.0.0.1:${(server.address() as AddressInfo).port}/`);
  expect(await page.evaluate(() => workerPage.run())).toEqual(EXPECTED_REPORT);
});
