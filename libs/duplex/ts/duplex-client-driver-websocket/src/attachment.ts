import { Role } from '@typeport/duplex-core';
import { WebSocketAttachment } from '@typeport/duplex-transport-websocket';

export const webSocketClientAttachment = new WebSocketAttachment(Role.Client);
