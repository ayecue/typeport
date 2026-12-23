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
        members = type.Members.ToDictionary(GetMemberText, member => member.Value);
    }

    public string GetText(T value)
    {
        var number = toValue(value);
        var member =
            type.Members.FirstOrDefault(candidate => candidate.Value == number)
            ?? throw new ArgumentOutOfRangeException(
                nameof(value),
                $"no member {number} of `{type.Name}`"
            );

        return GetMemberText(member);
    }

    public string GetText(T value, ushort minor)
    {
        if (additions.TryGetValue(toValue(value), out var since) && minor < since)
        {
            throw new JsonEncodeException(JsonEncodeFailure.Unavailable);
        }

        return GetText(value);
    }

    public void Write(JsonWriter writer, T value) =>
        writer.WriteString(GetText(value, writer.Minor));

    public T Read(JsonReader reader) => ReadMember(reader.ReadString(), reader.Fail);

    public T ReadKey(JsonReader reader, string text) => ReadMember(text, reader.FailKey);

    private T ReadMember(string text, Func<string, JsonDecodeException> createException) =>
        members.TryGetValue(text, out var value)
            ? fromValue(value)
            : throw createException(
                $"`{text}` isn't a member of `{type.Name}`{FormatMemberList()}"
            );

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
