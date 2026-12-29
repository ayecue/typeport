import type { BinaryWriter } from '@typeport/typecast-binary';

import { Message, type StreamExchange, type StreamResponse } from '@typeport/duplex-core';
import { ProviderChannel } from '@typeport/duplex-provider';
import type { Transport } from '@typeport/duplex-transport';
import { Calculation, CalculationPeer } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { NO_CHECKS } from '@typeport/duplex-test-support/harness/channel';

/** The calculator fixture has no request with streams in both directions. */
export class Echo extends Message<
  CalculationPeer.Calculator,
  object,
  StreamExchange<void, string, StreamResponse<void, void, string>>
> {
  static readonly id = 0;
  static readonly since = 0;
  static readonly sender = CalculationPeer.Calculator;
  static override readonly limit = 128 * 1024;
  static override readonly hasResponse = true;
  static override readonly hasMessageStream = true;
  static override readonly hasResponseStream = true;

  constructor() {
    super({});
  }

  write(): void {}

  static writeMessageItem(writer: BinaryWriter, item: string): void {
    writer.writeString(item);
  }
}

const PROTOCOL = { ...Calculation, messages: [[Echo], Calculation.messages[1]] } as const;

export class EchoChannel extends ProviderChannel<typeof PROTOCOL, CalculationPeer.Calculator> {
  constructor(transport: Transport) {
    super(transport, PROTOCOL, CalculationPeer.Calculator, NO_CHECKS);
  }
}
