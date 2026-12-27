#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Typecast.Json.Values;

/// <summary>
/// A member is written as its <c>texts</c> entry or its name; writing a member newer than the writer's minor fails.
/// </summary>
public sealed class JsonEnumerationCodec<T> : IJsonCodec<T>, IVersionedJsonKeyCodec<T>
    where T : struct, Enum
{
    private const int MemberListLimit = 10;

    private readonly EnumType type;
    private readonly Func<T, uint> toValue;
    private readonly Func<uint, T> fromValue;
    private readonly IReadOnlyDictionary<uint, ushort> additions;
    private readonly IReadOnlyDictionary<uint, string> texts;
    private readonly Dictionary<string, uint> members;
    private readonly Dictionary<uint, string> namesByValue;

    public JsonEnumerationCodec(
        EnumType type,
        Func<T, uint> toValue,
        Func<uint, T> fromValue,
        IReadOnlyDictionary<uint, ushort>? additions = null,
        IReadOnlyDictionary<uint, string>? texts = null
    )
    {
        this.type = type;
        this.toValue = toValue;
        this.fromValue = fromValue;
        this.additions = additions ?? new Dictionary<uint, ushort>();
        this.texts = texts ?? new Dictionary<uint, string>();
        members = new Dictionary<string, uint>(type.Members.Count);
        namesByValue = new Dictionary<uint, string>(type.Members.Count);
        foreach (var member in type.Members)
        {
            var memberText = GetMemberText(member);
            members.Add(memberText, member.Value);
            namesByValue[member.Value] = memberText;
        }
    }

    public string GetText(T value)
    {
        var number = toValue(value);
        if (!namesByValue.TryGetValue(number, out var memberText))
        {
            throw new ArgumentOutOfRangeException(
                nameof(value),
                $"no member {number} of `{type.Name}`"
            );
        }

        return memberText;
    }

    public string GetText(T value, ushort minor)
    {
        var number = toValue(value);
        if (additions.Count > 0 && additions.TryGetValue(number, out var since) && minor < since)
        {
            throw new JsonEncodeException(JsonEncodeFailure.Unavailable);
        }

        if (!namesByValue.TryGetValue(number, out var memberText))
        {
            throw new ArgumentOutOfRangeException(
                nameof(value),
                $"no member {number} of `{type.Name}`"
            );
        }

        return memberText;
    }

    public void Write(JsonWriter writer, T value) =>
        writer.WriteString(GetText(value, writer.Minor));

    public T Read(JsonReader reader) => ReadMember(reader, reader.ReadString(), isKey: false);

    public T ReadKey(JsonReader reader, string text) => ReadMember(reader, text, isKey: true);

    private T ReadMember(JsonReader reader, string text, bool isKey)
    {
        if (members.TryGetValue(text, out var value))
        {
            return fromValue(value);
        }

        var message = $"`{text}` isn't a member of `{type.Name}`{FormatMemberList()}";
        throw isKey ? reader.FailKey(message) : reader.Fail(message);
    }

    private string FormatMemberList() =>
        type.Members.Count > MemberListLimit
            ? ""
            : "; the members are "
                + string.Join(", ", type.Members.Select(member => $"`{GetMemberText(member)}`"));

    private string GetMemberText(MemberType member)
    {
        return texts.TryGetValue(member.Value, out var text) ? text : member.Name;
    }
}
