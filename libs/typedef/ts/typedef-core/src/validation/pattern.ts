const START_STATE_OFFSET = 0;
const STATE_COUNT_OFFSET = 2;
const SLOT_COUNT_OFFSET = 6;
const CLASS_TABLE_OFFSET = 10;
const CLASS_TABLE_LENGTH = 256;
const MAX_DENSE_ENTRIES = 65_536;

export class Pattern {
  private readonly dense: Uint16Array | undefined;
  private readonly denseShift: number;
  private readonly startScaled: number;

  private constructor(
    private readonly byteClasses: Uint8Array,
    private readonly start: number,
    private readonly base: Int32Array,
    private readonly next: Uint16Array,
    private readonly owner: Uint16Array,
    private readonly acceptance: Uint8Array
  ) {
    let maxClass = 0;

    for (let i = 0; i < byteClasses.length; i++) {
      const value = byteClasses[i]!;

      if (value <= maxClass) continue;
      maxClass = value;
    }

    let shift = 0;
    let stride = 1;

    while (stride <= maxClass) {
      stride <<= 1;
      shift++;
    }

    const states = base.length;
    const totalEntries = states * stride;

    if (states > 0 && totalEntries <= MAX_DENSE_ENTRIES && totalEntries <= 0xffff) {
      this.dense = Pattern.buildDenseTable(states, maxClass, shift, totalEntries, base, next, owner);
      this.denseShift = shift;
      this.startScaled = start << shift;
    } else {
      this.dense = undefined;
      this.denseShift = 0;
      this.startScaled = 0;
    }
  }

  private static buildDenseTable(
    states: number,
    maxClass: number,
    shift: number,
    totalEntries: number,
    base: Int32Array,
    next: Uint16Array,
    owner: Uint16Array
  ): Uint16Array {
    const dense = new Uint16Array(totalEntries);

    for (let state = 1; state < states; state++) {
      const stateBase = base[state]!;
      const rowOffset = state << shift;

      for (let cls = 0; cls <= maxClass; cls++) {
        const slot = stateBase + cls;

        if (owner[slot] !== state) continue;
        dense[rowOffset + cls] = next[slot]! << shift;
      }
    }

    return dense;
  }

  static decode(base64: string): Pattern {
    const raw = atob(base64);
    const bytes = new Uint8Array(raw.length);

    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);

    const view = new DataView(bytes.buffer);
    const states = view.getUint32(STATE_COUNT_OFFSET, true);
    const slots = view.getUint32(SLOT_COUNT_OFFSET, true);
    let offset = CLASS_TABLE_OFFSET + CLASS_TABLE_LENGTH;

    // Each state has a 32-bit base; each slot has a 16-bit target and owner.
    const tableBytes = (states + slots) * Uint32Array.BYTES_PER_ELEMENT;

    // Let DataView report truncated tables before allocating from the supplied counts.
    if (tableBytes > 0) view.getUint8(offset + tableBytes - 1);

    const base = new Int32Array(states);
    const next = new Uint16Array(slots);
    const owner = new Uint16Array(slots);

    for (let i = 0; i < states; i++, offset += 4) base[i] = view.getUint32(offset, true);
    for (let i = 0; i < slots; i++, offset += 2) next[i] = view.getUint16(offset, true);
    for (let i = 0; i < slots; i++, offset += 2) owner[i] = view.getUint16(offset, true);

    return new Pattern(
      bytes.slice(CLASS_TABLE_OFFSET, CLASS_TABLE_OFFSET + CLASS_TABLE_LENGTH),
      view.getUint16(START_STATE_OFFSET, true),
      base,
      next,
      owner,
      bytes.slice(offset, offset + states)
    );
  }

  matches(bytes: Uint8Array, start: number, end: number): boolean {
    const classes = this.byteClasses;
    const dense = this.dense;

    if (dense !== undefined) {
      let state = this.startScaled;

      for (let index = start; index < end; index++) state = dense[state + classes[bytes[index]!]!]!;

      return this.acceptance[state >>> this.denseShift] === 1;
    }

    const base = this.base;
    const owner = this.owner;
    const next = this.next;
    let state = this.start;

    for (let index = start; index < end; index++) {
      const slot = base[state]! + classes[bytes[index]!]!;

      if (owner[slot] !== state) return false;
      state = next[slot]!;
    }

    return this.acceptance[state] === 1;
  }
}
