export const CURSOR_SAFE = Symbol('cursorSafe');
export const READ_OBJECT_CURSOR = Symbol('readObjectCursor');
export const SNAPSHOT_READER = Symbol('snapshotReader');
export const KEY_SNAPSHOT_READER = Symbol('keySnapshotReader');

export function isCursorSafe(codec: unknown): boolean {
  return (
    typeof codec === 'object' && codec !== null && (codec as { readonly [CURSOR_SAFE]?: boolean })[CURSOR_SAFE] === true
  );
}
