export interface Limits {
  readonly queuedItems: number;
  readonly pendingItems: number;
  readonly activeResponses: number;
  readonly readyItems: number;
}

export const DEFAULT_LIMITS: Limits = {
  queuedItems: 2048,
  pendingItems: 16_384,
  activeResponses: 8192,
  readyItems: 16_384
};

export const DEFAULT_MAX_MESSAGE = 64 * 1024 * 1024;
