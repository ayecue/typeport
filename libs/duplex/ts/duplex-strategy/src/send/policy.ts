import type { Bundle } from '../ordered/bundle.js';
import type { OutgoingCatalog, OutgoingType } from './catalog.js';
import type { SendDescription, SendSession } from './description.js';

export type PendingEncoding = 'copy' | 'encode' | 'unavailable';

export interface SendPolicy<T extends OutgoingType> {
  readonly catalog: OutgoingCatalog<T>;
  describe(type: T, bundle: Bundle | undefined, prompt: boolean): SendDescription;
  selectPending(type: T, session: SendSession): PendingEncoding;
}
