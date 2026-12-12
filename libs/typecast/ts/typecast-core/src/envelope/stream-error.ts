export class StreamError extends RangeError {
  static createRecordSize(length: number, maximum: number): StreamError {
    return new StreamError(`a record of ${length} bytes is longer than ${maximum}`);
  }

  static createHeaderSize(maximum: number): StreamError {
    return new StreamError(`a record header exceeds ${maximum} bytes`);
  }

  static createIncomplete(): StreamError {
    return new StreamError('the input ends inside a record');
  }

  override name = 'StreamError';
}
