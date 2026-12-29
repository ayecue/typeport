import { LogLevel, createEventLog } from '@typeport/duplex-event-log';
import { collectChannelMetrics } from '@typeport/duplex-metrics-channel';
import { collectTransportMetrics } from '@typeport/duplex-metrics-transport';
import { type MemoryLink, NO_CHECKS, settle } from '@typeport/duplex-test-support/harness/channel';

export const CONFIGURATIONS = Array.from({ length: 8 }, (_, mask) => ({
  transport: (mask & 1) !== 0,
  channel: (mask & 2) !== 0,
  events: (mask & 4) !== 0
}));

export type Configuration = (typeof CONFIGURATIONS)[number];

export async function deliverAll(link: MemoryLink): Promise<void> {
  for (let round = 0; round < 6; round++) {
    link.deliver();
    await settle();
  }
}

export function monitoring(config: Configuration, capacity = 64) {
  return {
    transportOptions: {
      metrics: config.transport ? collectTransportMetrics : undefined,
      logger: config.events ? createEventLog({ level: LogLevel.Information, capacity }) : undefined
    },
    channelOptions: { ...NO_CHECKS, metrics: config.channel ? collectChannelMetrics : undefined }
  };
}
