import { ReceiveWindow } from '../../src/channel/streams/receive-window.js';

export function collectGrants(receiveWindow: ReceiveWindow, itemCount: number, bytesEach: number): number[] {
  const grantedCredits: number[] = [];
  const initialGrant = receiveWindow.getInitialGrant();

  if (initialGrant > 0) grantedCredits.push(initialGrant);
  for (let index = 0; index < itemCount; index++) {
    receiveWindow.recordReceipt(bytesEach);

    const count = receiveWindow.ackItem();

    if (!(count > 0)) continue;
    grantedCredits.push(count);
  }

  return grantedCredits;
}
