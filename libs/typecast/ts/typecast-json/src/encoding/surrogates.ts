type WellFormedString = string & { isWellFormed(): boolean };

const LONE_SURROGATE = /\p{Surrogate}/u;
const HAS_IS_WELL_FORMED = typeof (String.prototype as { isWellFormed?: unknown }).isWellFormed === 'function';

export function hasLoneSurrogate(text: string): boolean {
  return HAS_IS_WELL_FORMED ? !(text as WellFormedString).isWellFormed() : LONE_SURROGATE.test(text);
}
