import type { MemberMetadata } from '@typeport/typedef-core';

import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonEnumerationNamespace, JsonValueCodec } from './codec.js';

/** A member is written as its `jsonTexts` entry or its name; writing a member newer than the writer's minor fails. */
export class JsonEnumerationCodec<T extends number> implements JsonValueCodec<T> {
  readonly name: string;
  readonly #getType: () => JsonEnumerationNamespace;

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
    const type = this.#getType();

    if (minor !== undefined && minor < (type.jsonAdditions?.get(value) ?? 0))
      throw new JsonEncodeError(JsonEncodeFailure.Unavailable);

    const member = type.members.find((candidate) => candidate.value === value);

    if (member === undefined) throw new RangeError(`no member ${value} of \`${this.name}\``);

    return JsonEnumerationCodec.getMemberText(type, member);
  }

  write(writer: JsonWriter, value: T): void {
    writer.writeString(this.getText(value, writer.minor));
  }

  read(reader: JsonReader): T {
    const text = reader.readString();
    const type = this.#getType();
    const member = type.members.find((candidate) => JsonEnumerationCodec.getMemberText(type, candidate) === text);

    if (member === undefined) {
      throw reader.fail(`\`${text}\` isn't a member of \`${this.name}\`${JsonEnumerationCodec.formatMemberList(type)}`);
    }

    return member.value as T;
  }
}
