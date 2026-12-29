import type { Bundle } from '@typeport/duplex-strategy';

import type { Limits } from '../configuration/options.js';
import type { ChannelMetricsFactory } from '../monitoring/channel.js';
import type { PayloadCodec } from '../codec/payload.js';
import type { HealthCheck } from '@typeport/duplex-core';

export interface ChannelOptions {
  readonly metrics?: ChannelMetricsFactory;
  healthCheck?: HealthCheck | false;
  bundle?: Bundle;
  limits?: Partial<Limits>;
  streamWindow?: number;

  maxMessage?: number;

  skipValidation?: boolean;
  /** Both peers must use the same codec. */
  codec?: PayloadCodec;
}

export interface SendOptions {
  readonly signal?: AbortSignal;
  readonly bundle?: Bundle;
}
