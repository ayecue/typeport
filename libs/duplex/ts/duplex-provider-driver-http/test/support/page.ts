import { ChannelError, Transport } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import { HttpDriver, type Downstream } from '@typeport/duplex-client-driver-http';

import { Add, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';

export async function add(url: string, downstream: Downstream, count: number): Promise<number | string> {
  const owner = Transport.prepare(new HttpDriver({ url, downstream }));
  const user = new UserChannel(owner.transport, { healthCheck: false });
  let sum = 0n;

  owner.start();

  try {
    for (let index = 0; index < count; index++) sum = await user.send(new Add({ a: sum, b: 1n }));

    return Number(sum);
  } catch (error) {
    if (error instanceof ChannelError && error.code !== undefined) return ErrorCode[error.code];
    throw error;
  } finally {
    user.close();
    owner.dispose();
  }
}
