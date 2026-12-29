import { BODY } from '@typeport/typedef-core';

import { Message, type ValueResponse } from '../../src/index.js';

export interface PingBody {
  text: string;
}

export class Ping extends Message<1, PingBody> {
  static override readonly limit = 1024;

  get text(): string {
    return this[BODY].text;
  }

  get body(): PingBody {
    return this[BODY];
  }
}

export class PingReply extends Message<1, { question: string }, ValueResponse<string, 'bad'>> {
  get question(): string {
    return this[BODY].question;
  }
}

export class KeyedPing extends Message<0, { id: number }> {
  static readonly id = 0;
  static readonly since = 0;
  static readonly sender = 0;

  static getSnapshotKey(message: KeyedPing): number {
    return message[BODY].id;
  }
}
