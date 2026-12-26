export class EntropyUnavailable extends Error {
  override readonly name = 'EntropyUnavailable';

  constructor() {
    super('no secret randomness to secure the transport with');
  }
}
