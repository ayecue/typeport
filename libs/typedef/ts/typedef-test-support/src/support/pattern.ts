import { Pattern } from '@typeport/typedef-core';

/** `[a-z]+` in the pattern table format that generators write. */
export function createLowercasePattern(): Pattern {
  const states = 3;
  const slots = 2;
  const classes = Array.from({ length: 256 }, (_, byte) => (byte >= 0x61 && byte <= 0x7a ? 0 : 1));
  const bytes = new Uint8Array(10 + 256 + states * 4 + slots * 2 * 2 + states);
  const view = new DataView(bytes.buffer);
  let offset = 10 + 256;

  view.setUint16(0, 1, true);
  view.setUint32(2, states, true);
  view.setUint32(6, slots, true);
  bytes.set(classes, 10);
  for (const base of [0, 0, 1]) offset = (view.setUint32(offset, base, true), offset + 4);
  for (const next of [2, 2]) offset = (view.setUint16(offset, next, true), offset + 2);
  for (const owner of [1, 2]) offset = (view.setUint16(offset, owner, true), offset + 2);
  bytes.set([0, 0, 1], offset);

  return Pattern.decode(btoa(String.fromCharCode(...bytes)));
}
