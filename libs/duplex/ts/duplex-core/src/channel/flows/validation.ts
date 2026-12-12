import type { BinaryReader } from '@typeport/typecast-binary';
import { Requirement, Violation } from '../../definition.generated.js';
import { ChannelError } from '../../errors.js';

export class Validation {
  static createInvalid(requirement: Requirement): ChannelError<never> {
    return ChannelError.createInvalid(new Violation({ path: [], requirement }));
  }

  static prepareBody(validates: boolean, limit: number, body: BinaryReader): void {
    if (!validates) return;
    if (body.end - body.offset > limit) throw Validation.createInvalid(Requirement.Limit);
    body.validates = true;
  }

  static validateItem(validates: boolean, items: readonly [number, number], count: number): void {
    if (validates && count > items[1]) throw Validation.createInvalid(Requirement.MaxLength);
  }

  static validateEnd(validates: boolean, items: readonly [number, number], count: number): void {
    if (validates && count < items[0]) throw Validation.createInvalid(Requirement.MinLength);
  }
}
