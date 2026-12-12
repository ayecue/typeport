export enum EncodeFailure {
  Unavailable
}

const ENCODE_FAILURE_MESSAGES: Readonly<Record<EncodeFailure, string>> = {
  [EncodeFailure.Unavailable]: 'the minor written does not declare the value'
};

export class EncodeError extends Error {
  override readonly name = 'EncodeError';

  constructor(readonly failure: EncodeFailure) {
    super(ENCODE_FAILURE_MESSAGES[failure]);
  }
}
