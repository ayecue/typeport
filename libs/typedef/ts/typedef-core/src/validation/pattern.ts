const START_STATE_OFFSET = 0;
const STATE_COUNT_OFFSET = 2;
const SLOT_COUNT_OFFSET = 6;
const CLASS_TABLE_OFFSET = 10;
const CLASS_TABLE_LENGTH = 256;

export class Pattern {
  private constructor(
    private readonly byteClasses: Uint8Array,
    private readonly start: number,
    private readonly base: Uint32Array,
    private readonly next: Uint16Array,
    private readonly owner: Uint16Array,
    private readonly acceptance: Uint8Array
  ) {}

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

    const base = new Uint32Array(states);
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
    let state = this.start;

    for (let index = start; index < end; index++) {
      const slot = this.base[state]! + this.byteClasses[bytes[index]!]!;

      if (this.owner[slot] !== state) return false;
      state = this.next[slot]!;
    }

    return this.acceptance[state] === 1;
  }
}
