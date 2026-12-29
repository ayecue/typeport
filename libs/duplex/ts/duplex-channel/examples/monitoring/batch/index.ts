import type { DetachedChannelSample } from './channel-sample.js';
import type { DetachedTransportSample } from './transport-sample.js';

/** One bounded group of copied scalars. Local IDs are unique per owner only. */
export interface DetachedBatch {
  readonly ownerId: number;
  readonly sequence: number;
  readonly sampleTimeMs: number;
  readonly transports: readonly DetachedTransportSample[];
  readonly channels: readonly DetachedChannelSample[];
}
