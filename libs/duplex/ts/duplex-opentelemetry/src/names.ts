import { ErrorCode, Role } from '@typeport/duplex-core';

/** Instrumentation scope for the meter and tracer that the application supplies. */
export const SCOPE_NAME = 'typeport.duplex';

export const ROLE_ATTRIBUTE = `${SCOPE_NAME}.role`;

export const Names = {
  toSnakeCase(name: string): string {
    return name.replace(/\B[A-Z]/g, (letter) => `_${letter}`).toLowerCase();
  },

  /** Undefined for a code that this version doesn't define. */
  getErrorCodeName(this: void, code: ErrorCode): string | undefined {
    const name: unknown = ErrorCode[code];

    return typeof name === 'string' ? Names.toSnakeCase(name) : undefined;
  },

  getRoleName(role: Role): string {
    return role === Role.Client ? 'client' : 'provider';
  }
};
