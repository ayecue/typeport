export const route = { channel: 'probe', channelId: 7 };
export const authenticated = { ...route, security: 'authenticated' as const };
