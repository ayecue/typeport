/** A final reply can arrive during a capacity check, before its caller receives it. */
export interface FrameLifetime {
  readonly isActive: boolean;
}
