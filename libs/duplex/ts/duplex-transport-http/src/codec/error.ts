export class CodecError extends Error {
  override readonly name = 'CodecError';

  constructor(options?: ErrorOptions) {
    super('invalid duplex HTTP record', options);
  }
}
