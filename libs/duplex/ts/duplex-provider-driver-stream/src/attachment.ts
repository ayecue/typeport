import { Role } from '@typeport/duplex-core';
import { StreamAttachment } from '@typeport/duplex-transport-stream';

export const providerStreamAttachment = StreamAttachment.create(Role.Provider);
