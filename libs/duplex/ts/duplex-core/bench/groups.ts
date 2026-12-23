import type { BenchGroup } from './case.js';
import { bursts, egress, fragmentation } from './cases/egress.js';
import { notifications } from './cases/notifications.js';
import { overload } from './cases/overload.js';
import { requests } from './cases/requests.js';
import { streams } from './cases/streams.js';

export const groups: readonly BenchGroup[] = [
  requests,
  notifications,
  streams,
  egress,
  fragmentation,
  bursts,
  overload
];
