import { Role } from '@typeport/duplex-core';
import { WorkerAttachment } from '@typeport/duplex-transport-worker';

export const clientWorkerAttachment = WorkerAttachment.create(Role.Client);
