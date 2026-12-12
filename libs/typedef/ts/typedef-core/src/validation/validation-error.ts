import { Requirement, REQUIREMENT_MESSAGES } from './requirement.js';

/** `path`: field, list item and record entry indices, outermost first; empty for the validated value itself. */
export class ValidationError extends Error {
  override readonly name = 'ValidationError';

  constructor(
    readonly requirement: Requirement,
    readonly path: readonly number[] = []
  ) {
    super(`${REQUIREMENT_MESSAGES[requirement]} at [${path.join(', ')}]`);
  }

  static describeRequirement(requirement: Requirement): string {
    return REQUIREMENT_MESSAGES[requirement];
  }

  static describeBound(requirement: Requirement, bound: number | bigint): string {
    switch (requirement) {
      case Requirement.MinLength:
        return `fewer bytes, items or entries than the ${bound} required`;
      case Requirement.MaxLength:
        return `more bytes, items or entries than the ${bound} allowed`;
      case Requirement.Minimum:
        return `below the minimum of ${bound}`;
      case Requirement.Maximum:
        return `above the maximum of ${bound}`;
      case Requirement.Pattern:
        return REQUIREMENT_MESSAGES[requirement];
    }
  }
}
