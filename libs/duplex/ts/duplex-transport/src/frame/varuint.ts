export const Varuint = {
  getLength(value: number): number {
    const remaining = value >>> 0;

    if (remaining < 128) return 1;
    if (remaining < 16_384) return 2;
    if (remaining < 2_097_152) return 3;
    if (remaining < 268_435_456) return 4;

    return 5;
  }
};
