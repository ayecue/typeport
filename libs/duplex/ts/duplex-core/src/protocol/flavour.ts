export interface HealthCheck {
  interval: number;
  unhealthyThreshold: number;
  closeThreshold: number;
}

export const DEFAULT_HEALTH_CHECK: HealthCheck = { interval: 5_000, unhealthyThreshold: 2, closeThreshold: 3 };

export interface TransportFlavour {
  readonly healthCheck?: Partial<HealthCheck> | false;
  readonly streamWindow?: number;
  readonly timeout?: number;
  readonly maxMessage?: number;
}
