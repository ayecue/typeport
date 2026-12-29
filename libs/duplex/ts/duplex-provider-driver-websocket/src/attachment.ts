import { Role } from '@typeport/duplex-core';
import { WebSocketAttachment } from '@typeport/duplex-transport-websocket';

export const webSocketProviderAttachment = new WebSocketAttachment(Role.Provider);
