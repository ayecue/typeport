import type { MessageTarget } from '../../src/index.js';
import { runWorker } from './service.js';

// The DOM types describe a page, where `postMessage` takes an origin.
runWorker(globalThis as unknown as MessageTarget);
