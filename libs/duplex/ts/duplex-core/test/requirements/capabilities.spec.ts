import { describe, expect, it } from 'vitest';

import { Capabilities, Role } from '../../src/index.js';

describe('Capabilities', () => {
  it('should define disjoint client provider persistent bits and combined all', () => {
    expect(Capabilities.CLIENT).toBe(0b001);
    expect(Capabilities.PROVIDER).toBe(0b010);
    expect(Capabilities.PERSISTENT).toBe(0b100);
    expect(Capabilities.NONE).toBe(0);
    expect(Capabilities.ALL).toBe(0b111);
    expect(Capabilities.CLIENT | Capabilities.PROVIDER | Capabilities.PERSISTENT).toBe(Capabilities.ALL);
    expect(Capabilities.CLIENT & Capabilities.PROVIDER).toBe(0);
    expect(Capabilities.CLIENT & Capabilities.PERSISTENT).toBe(0);
    expect(Capabilities.PROVIDER & Capabilities.PERSISTENT).toBe(0);
  });

  it('should require the matching role bit even when no extra flags are required', () => {
    expect(Capabilities.supports(Capabilities.CLIENT, Role.Client, Capabilities.NONE)).toBe(true);
    expect(Capabilities.supports(Capabilities.PROVIDER, Role.Client, Capabilities.NONE)).toBe(false);
    expect(Capabilities.supports(Capabilities.NONE, Role.Client, Capabilities.NONE)).toBe(false);
    expect(Capabilities.supports(Capabilities.PROVIDER, Role.Provider, Capabilities.NONE)).toBe(true);
    expect(Capabilities.supports(Capabilities.CLIENT, Role.Provider, Capabilities.NONE)).toBe(false);
    expect(Capabilities.supports(Capabilities.NONE, Role.Provider, Capabilities.NONE)).toBe(false);
  });

  it('should allow extra capability bits beyond the required mask', () => {
    const extra = 0b1000_0000;
    const capabilities = Capabilities.CLIENT | Capabilities.PERSISTENT | extra;

    expect(Capabilities.supports(capabilities, Role.Client, Capabilities.NONE)).toBe(true);
    expect(Capabilities.supports(capabilities, Role.Client, Capabilities.PERSISTENT)).toBe(true);
    expect(Capabilities.supports(Capabilities.ALL | extra, Role.Provider, Capabilities.ALL)).toBe(true);
  });

  it('should require every requested flag bit rather than any overlap', () => {
    const partial = Capabilities.CLIENT | Capabilities.PERSISTENT;

    expect(Capabilities.supports(partial, Role.Client, Capabilities.PERSISTENT | Capabilities.PROVIDER)).toBe(false);
    expect(Capabilities.supports(partial, Role.Client, Capabilities.CLIENT | Capabilities.PERSISTENT)).toBe(true);
    expect(Capabilities.supports(Capabilities.PERSISTENT, Role.Client, Capabilities.PERSISTENT)).toBe(false);
    expect(Capabilities.supports(Capabilities.ALL, Role.Client, Capabilities.ALL)).toBe(true);
  });

  it('should evaluate the role and flag matrix consistently', () => {
    const cases = [
      {
        capabilities: Capabilities.CLIENT | Capabilities.PERSISTENT,
        role: Role.Client,
        required: Capabilities.PERSISTENT,
        expected: true
      },
      {
        capabilities: Capabilities.PROVIDER | Capabilities.PERSISTENT,
        role: Role.Provider,
        required: Capabilities.PERSISTENT,
        expected: true
      },
      {
        capabilities: Capabilities.PROVIDER | Capabilities.PERSISTENT,
        role: Role.Client,
        required: Capabilities.PERSISTENT,
        expected: false
      },
      { capabilities: Capabilities.CLIENT, role: Role.Client, required: Capabilities.PERSISTENT, expected: false },
      { capabilities: Capabilities.ALL, role: Role.Provider, required: Capabilities.ALL, expected: true }
    ] as const;

    for (const entry of cases) {
      expect(Capabilities.supports(entry.capabilities, entry.role, entry.required)).toBe(entry.expected);
    }
  });
});
