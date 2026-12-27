import { type DeliverySender, DeliveryStatus, type KeyedType, type StrategyType } from '@typeport/duplex-strategy';

export class DeliverySenderProbe<T extends KeyedType, R extends number = number> implements DeliverySender<T> {
  nextSubmissionStatus: DeliveryStatus = DeliveryStatus.Stored;
  nextInvalidateResult = true;

  constructor(
    readonly role: R,
    public connection = 17,
    public version = { major: 1, minor: 1, native: true },
    public maxMessage = 8192
  ) {}

  bind<O>(_type: T, _strategy: StrategyType<O>, _options: NoInfer<O>): void {}

  submit(_message: InstanceType<T>): DeliveryStatus {
    return this.nextSubmissionStatus;
  }

  invalidate(_type: T, _key: number): boolean {
    return this.nextInvalidateResult;
  }

  flush(): void {}
}
