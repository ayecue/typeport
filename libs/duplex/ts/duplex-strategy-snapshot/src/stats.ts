export interface SnapshotStats {
  readonly pendingBytes: number;
  readonly pendingKeys: number;
  readonly replaced: number;
  readonly expired: number;
  readonly invalidated: number;
  readonly committed: number;
}
