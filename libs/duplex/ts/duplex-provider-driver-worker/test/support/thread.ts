import { parentPort } from 'node:worker_threads';

import type { MessageTarget } from '../../src/index.js';
import { runWorker } from './service.js';

runWorker(parentPort as unknown as MessageTarget);
