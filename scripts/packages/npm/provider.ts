import { ProviderWorkerDriver } from '@typeport/duplex-provider-driver-worker';
import { type Add, CalculatorChannel, CalculatorRouter } from './calculator.provider.js';

class Arithmetic extends CalculatorRouter {
  override handleAdd(message: Add): bigint {
    return message.a + message.b;
  }
}

export function listen(port: MessagePort) {
  const owner = ProviderWorkerDriver.adopt(port);

  new CalculatorChannel(owner.transport, { routers: [new Arithmetic()] });
  owner.start();

  return owner;
}
