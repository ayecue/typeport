import type { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { Route } from './route.js';

export const FRAME_KIND_MASK = 0x7f;
export const LAST_FRAME = 0x80;
export const MAX_ALIASES = Math.floor(((1 << 14) - 1) / 2);

const ID_FLAG = 1;
const NO_ALIAS = 0;

export const MessageKey = {
  create(typeId: number, hasId: boolean): number {
    return typeId * 2 + (hasId ? ID_FLAG : 0);
  },

  getTypeId(key: number): number {
    return Math.floor(key / 2);
  },

  hasId(key: number): boolean {
    return key % 2 === ID_FLAG;
  }
};

export enum SliceKeyKind {
  NoAlias,
  Announcement,
  Alias
}

export type SliceKey =
  | { readonly kind: SliceKeyKind.NoAlias; readonly route: Route }
  | { readonly kind: SliceKeyKind.Announcement; readonly alias: number; readonly route: Route }
  | { readonly kind: SliceKeyKind.Alias; readonly alias: number };

export const SliceKey = {
  write(writer: BinaryWriter, key: SliceKey): void {
    switch (key.kind) {
      case SliceKeyKind.NoAlias:
        writer.writeU32(NO_ALIAS);
        Route.write(writer, key.route);
        break;
      case SliceKeyKind.Announcement:
        writer.writeU32(key.alias * 2 - 1);
        Route.write(writer, key.route);
        break;
      case SliceKeyKind.Alias:
        writer.writeU32(key.alias * 2);
        break;
    }
  },

  read(reader: BinaryReader): SliceKey {
    const key = reader.readU32();

    if (key === NO_ALIAS) return { kind: SliceKeyKind.NoAlias, route: Route.read(reader) };
    if (key % 2 === 1) return { kind: SliceKeyKind.Announcement, alias: (key + 1) / 2, route: Route.read(reader) };

    return { kind: SliceKeyKind.Alias, alias: key / 2 };
  }
};
