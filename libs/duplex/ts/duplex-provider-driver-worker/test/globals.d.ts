import type * as page from './support/page.js';

declare global {
  const workerPage: typeof page;
}
