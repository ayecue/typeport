import { Role } from '@typeport/duplex-core';
import { WorkerAttachment } from '@typeport/duplex-transport-worker';

export const providerWorkerAttachment = WorkerAttachment.create(Role.Provider);
