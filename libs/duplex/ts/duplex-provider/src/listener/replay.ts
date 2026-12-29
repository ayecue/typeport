import type { AckControl, SessionDefinition } from '@typeport/duplex-channel/endpoint';
import type { PreparedAck } from '../handshake/candidate.js';

/** Retains the Ack of the active session for a client that repeats its Open. */
export class AckReplay {
  #ack: PreparedAck | undefined;

  /** Retains the prepared Ack only if the channel installed its session. */
  update(session: SessionDefinition | undefined, preparedAck: PreparedAck | undefined): void {
    this.#ack = session !== undefined && preparedAck?.session === session ? preparedAck : undefined;
  }

  findAck(session: SessionDefinition): AckControl | undefined {
    return this.#ack?.session === session ? this.#ack.control : undefined;
  }
}
