import type { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { RoleCodec } from '../codec/definition.generated.js';
import type { Role } from '@typeport/duplex-core';

export const NO_CONNECTION = 0;

export interface Route {
  readonly from: Role;
  readonly channel: number;
  readonly connection: number | undefined;
}

export const Route = {
  write(writer: BinaryWriter, route: Route): void {
    RoleCodec.write(writer, route.from);
    writer.writeFixed32(route.channel);
    writer.writeFixed32(route.connection ?? NO_CONNECTION);
  },

  read(reader: BinaryReader): Route {
    const from = RoleCodec.read(reader);
    const channel = reader.readFixed32();
    const connection = reader.readFixed32();

    return { from, channel, connection: connection === NO_CONNECTION ? undefined : connection };
  },

  equals(a: Route, b: Route): boolean {
    return a === b || (a.channel === b.channel && a.from === b.from && a.connection === b.connection);
  },

  getPeerKey(route: Route): number {
    return route.channel * 2 + route.from;
  }
};
