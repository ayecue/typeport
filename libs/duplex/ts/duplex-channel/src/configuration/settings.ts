import { Bundle } from '@typeport/duplex-strategy';

import { NO_LIMIT } from '@typeport/duplex-transport/endpoint';
import { BinaryPayloadCodec } from '../codec/binary.js';
import type { ChannelMetricsFactory } from '../monitoring/channel.js';
import type { PayloadCodec } from '../codec/payload.js';
import { DEFAULT_HEALTH_CHECK, type HealthCheck, type TransportFlavour, type IMessage } from '@typeport/duplex-core';

import type { ChannelOptions } from '../endpoint/options.js';
import { DEFAULT_LIMITS, DEFAULT_MAX_MESSAGE, type Limits } from './options.js';

/** The checks that depend on the local role, since a provider can't trust its clients. */
export interface ValidationPolicy {
  readonly validatesInput: boolean;
  readonly enforcesTypeLimit: boolean;
}

export class ChannelSettings {
  readonly metrics: ChannelMetricsFactory | undefined;
  readonly healthCheck: HealthCheck | undefined;
  readonly streamWindow: number;
  readonly bundle: Bundle;
  readonly limits: Limits;
  readonly timeout: number | undefined;
  readonly maxMessage: number;
  readonly validates: boolean;
  readonly codec: PayloadCodec;
  readonly validatesInput: boolean;
  readonly #enforcesTypeLimit: boolean;

  constructor(
    options: ChannelOptions,
    flavour: TransportFlavour | undefined,
    window: number,
    policy: ValidationPolicy
  ) {
    this.metrics = options.metrics;
    this.validatesInput = policy.validatesInput;
    this.#enforcesTypeLimit = options.skipValidation !== true && policy.enforcesTypeLimit;

    const healthCheck = options.healthCheck ?? flavour?.healthCheck;

    this.healthCheck = healthCheck === false ? undefined : { ...DEFAULT_HEALTH_CHECK, ...healthCheck };
    this.streamWindow = options.streamWindow ?? flavour?.streamWindow ?? window;

    const bundle = options.bundle ?? Bundle.COMMON;

    this.bundle = bundle === Bundle.COMMON ? bundle : Object.freeze({ key: bundle.key });
    this.limits = { ...DEFAULT_LIMITS, ...options.limits };
    this.timeout = flavour?.timeout;
    this.maxMessage = options.maxMessage ?? flavour?.maxMessage ?? DEFAULT_MAX_MESSAGE;
    this.validates = options.skipValidation !== true;
    this.codec = options.codec ?? BinaryPayloadCodec.INSTANCE;
  }

  get validatesOutput(): boolean {
    return this.validates;
  }

  getBodyLimit(type: IMessage): number {
    return this.#enforcesTypeLimit ? type.limit : NO_LIMIT;
  }
}
