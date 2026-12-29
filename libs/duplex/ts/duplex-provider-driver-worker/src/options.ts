import type { TransportOptions } from '@typeport/duplex-transport';
import type { WorkerAttachment, WorkerHostOptions } from '@typeport/duplex-transport-worker';

export interface ProviderWorkerOptions {
  /** Permits a further role on the same port. */
  readonly additionalAttachments?: readonly WorkerAttachment[];
  readonly transport?: TransportOptions;
}

export interface ProviderWorkerHostOptions extends ProviderWorkerOptions, WorkerHostOptions {}
