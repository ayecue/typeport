import type { BinaryReader } from '@typeport/typecast-binary';

import type { Session } from '../../../session/identity.js';
import type { AnyMessage, IMessage } from '@typeport/duplex-core';
import { Validation } from '../../validation.js';

/** Decodes a message with the layout its sender uses. */
export class RequestBody {
  static decodeRawMessage(session: Session, remoteType: IMessage, body: BinaryReader, validates: boolean): AnyMessage {
    Validation.prepareBody(validates, remoteType.limit, body);

    return session.decodeRawMessage(remoteType, body);
  }

  static readMessage(session: Session, remoteType: IMessage, body: BinaryReader, validates: boolean): AnyMessage {
    Validation.prepareBody(validates, remoteType.limit, body);

    return session.readMessage(remoteType, body);
  }
}
