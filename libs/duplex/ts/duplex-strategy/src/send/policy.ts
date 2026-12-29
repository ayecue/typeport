import type { Bundle } from '../ordered/bundle.js';
import type { OutgoingCatalog, OutgoingType } from './catalog.js';
import type { SendDescription, SendSession } from './description.js';

export enum PendingEncoding {
  Copy,
  Encode,
  Unavailable
}

export interface SendPolicy<T extends OutgoingType> {
  readonly catalog: OutgoingCatalog<T>;
  describe(type: T, bundle: Bundle | undefined, prompt: boolean): SendDescription;
  selectPendingEncoding(type: T, session: SendSession): PendingEncoding;
}
