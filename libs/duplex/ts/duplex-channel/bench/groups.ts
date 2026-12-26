import { do_not_optimize } from 'mitata';

import { createEgressGroup } from '../../duplex-transport/bench/egress.js';
import type { BenchGroup } from './case.js';
import { bursts, fragmentation } from './cases/egress.js';
import { notifications } from './cases/notifications.js';
import { overload } from './cases/overload.js';
import { requests } from './cases/requests.js';
import { streams } from './cases/streams.js';

export const groups: readonly BenchGroup[] = [
  requests,
  notifications,
  streams,
  createEgressGroup(do_not_optimize),
  fragmentation,
  bursts,
  overload
];
