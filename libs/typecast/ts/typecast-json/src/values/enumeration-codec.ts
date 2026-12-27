import type { MemberMetadata } from '@typeport/typedef-core';

import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import { CURSOR_SAFE } from '../read/internal.js';
import type { JsonReader } from '../read/reader.js';
import { JsonWriter } from '../write/writer.js';
import type { JsonEnumerationNamespace, JsonValueCodec } from './codec.js';

interface CachedMember<T extends number> {
  readonly value: T;
  readonly text: string;
  readonly quoted: string;
  readonly rawKey: string;
  readonly addedMinor: number;
}

interface EnumerationTable<T extends number> {
  readonly byValue: Map<number, CachedMember<T>>;
  readonly byText: Map<string, T>;
}

/** A member is written as its `jsonTexts` entry or its name; writing a member newer than the writer's minor fails. */
export class JsonEnumerationCodec<T extends number> implements JsonValueCodec<T> {
  readonly [CURSOR_SAFE] = true;
  readonly name: string;
  readonly #getType: () => JsonEnumerationNamespace;
  #table: EnumerationTable<T> | undefined;

  constructor(name: string, getType: () => JsonEnumerationNamespace) {
    this.name = name;
    this.#getType = getType;
  }

  static readonly MEMBER_LIST_LIMIT = 10;

  static formatMemberList(type: JsonEnumerationNamespace): string {
    if (type.members.length > JsonEnumerationCodec.MEMBER_LIST_LIMIT) return '';

    const texts = type.members.map((member) => `\`${JsonEnumerationCodec.getMemberText(type, member)}\``);

    return `; the members are ${texts.join(', ')}`;
  }

  static getMemberText(type: JsonEnumerationNamespace, member: MemberMetadata): string {
    return type.jsonTexts?.get(member.value) ?? member.name;
  }

  getText(value: T, minor?: number): string {
    return this.#resolveMember(value, minor).text;
  }

  getRawKey(value: T, minor?: number): string {
    return this.#resolveMember(value, minor).rawKey;
  }

  write(writer: JsonWriter, value: T): void {
    writer.writeRawString(this.#resolveMember(value, writer.minor).quoted);
  }

  read(reader: JsonReader): T {
    const text = reader.readString();
    const member = this.#getTable().byText.get(text);

    if (member === undefined) {
      throw reader.fail(
        `\`${text}\` isn't a member of \`${this.name}\`${JsonEnumerationCodec.formatMemberList(this.#getType())}`
      );
    }

    return member;
  }

  #resolveMember(value: T, minor?: number): CachedMember<T> {
    const member = this.#getTable().byValue.get(value);

    if (member === undefined) throw new RangeError(`no member ${value} of \`${this.name}\``);
    if (minor !== undefined && minor < member.addedMinor) throw new JsonEncodeError(JsonEncodeFailure.Unavailable);

    return member;
  }

  #getTable(): EnumerationTable<T> {
    if (this.#table !== undefined) return this.#table;

    const type = this.#getType();
    const byValue = new Map<number, CachedMember<T>>();
    const byText = new Map<string, T>();

    for (const member of type.members) {
      const text = JsonEnumerationCodec.getMemberText(type, member);
      const quoted = JsonWriter.quote(text);
      const addedMinor = type.jsonAdditions?.get(member.value) ?? 0;

      byValue.set(member.value, {
        value: member.value as T,
        text,
        quoted,
        rawKey: `${quoted}:`,
        addedMinor
      });
      if (byText.has(text)) continue;

      byText.set(text, member.value as T);
    }

    this.#table = { byValue, byText };

    return this.#table;
  }
}
