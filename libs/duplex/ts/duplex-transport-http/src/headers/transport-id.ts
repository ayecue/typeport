const ID_BYTES = 16;

export const TransportId = {
  createRandom(): string {
    return Array.from(crypto.getRandomValues(new Uint8Array(ID_BYTES)), (byte) =>
      byte.toString(16).padStart(2, '0')
    ).join('');
  },

  /** Returns the ID in lowercase digits, or `undefined` unless the text has 32 hexadecimal digits. */
  parse(text: string): string | undefined {
    return /^[0-9a-f]{32}$/i.test(text) ? text.toLowerCase() : undefined;
  }
} as const;
