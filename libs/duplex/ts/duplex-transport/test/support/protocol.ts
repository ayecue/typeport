import { SecurityLevel } from '@typeport/duplex-core';

export const route = { channel: 'probe', channelId: 7 };
export const authenticated = { ...route, security: SecurityLevel.Authenticated as const };
