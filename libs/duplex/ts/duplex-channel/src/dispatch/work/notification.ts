import type { BinaryReader } from '@typeport/typecast-binary';

import type { Session } from '../../session/identity.js';
import type { IMessage } from '@typeport/duplex-core';
import type { Work } from '@typeport/duplex-transport/endpoint';
import type { NotificationReceiver } from '../notifications.js';

export class NotificationWork implements Work {
  readonly #receiver: NotificationReceiver;
  readonly #session: Session;
  readonly #remoteType: IMessage;
  readonly #body: BinaryReader;

  constructor(receiver: NotificationReceiver, session: Session, remoteType: IMessage, body: BinaryReader) {
    this.#receiver = receiver;
    this.#session = session;
    this.#remoteType = remoteType;
    this.#body = body;
  }

  proceed(): void {
    this.#receiver.handle(this.#session, this.#remoteType, this.#body);
  }
}
