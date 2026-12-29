import { EncodeError, EncodeFailure } from '@typeport/typecast-binary';
import { Requirement as ValueRequirement, ValidationError } from '@typeport/typedef-core';

import { Requirement, Violation } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';

const REQUIREMENTS: Readonly<Record<ValueRequirement, Requirement>> = {
  [ValueRequirement.MinLength]: Requirement.MinLength,
  [ValueRequirement.MaxLength]: Requirement.MaxLength,
  [ValueRequirement.Minimum]: Requirement.Minimum,
  [ValueRequirement.Maximum]: Requirement.Maximum,
  [ValueRequirement.Pattern]: Requirement.Pattern
};

export class CodecErrorConverter {
  /** Returns an error that isn't a codec error unchanged, so that it retains its classification. */
  static convertError(error: unknown): unknown {
    if (error instanceof ValidationError)
      return ChannelError.createInvalid(
        new Violation({ path: [...error.path], requirement: REQUIREMENTS[error.requirement] })
      );
    if (error instanceof EncodeError && error.failure === EncodeFailure.Unavailable)
      return ChannelError.createUnavailable();

    return error;
  }
}
