using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex.Tests;

public sealed class MessageTypeTests
{
    [Fact]
    public void should_distinguish_response_presence_from_stream_presence()
    {
        var responseEnd = new PayloadType<int>("end");
        var unary = new ExchangeType(null, null, null, responseEnd, null);
        var streamItem = new PayloadType<int>("item");
        var requestStream = new StreamType(null, streamItem, null, 0, null, null);
        var responseStream = new StreamType(null, streamItem, null, 0, null, null);
        var streamedRequest = new ExchangeType(null, requestStream, null, responseEnd, null);
        var streamedResponse = new ExchangeType(null, null, responseStream, null, null);

        Assert.False(new MessageType("Note", 1, 0, Role.Client, 10, null).HasResponse);
        Assert.False(new MessageType("Note", 1, 0, Role.Client, 10, null).HasStream);

        var unaryMessage = new MessageType("Call", 2, 0, Role.Client, 10, unary);
        Assert.True(unaryMessage.HasResponse);
        Assert.False(unaryMessage.HasStream);

        var reqStreamMessage = new MessageType("Up", 3, 0, Role.Client, 10, streamedRequest);
        Assert.True(reqStreamMessage.HasResponse);
        Assert.True(reqStreamMessage.HasStream);

        var resStreamMessage = new MessageType("Down", 4, 0, Role.Client, 10, streamedResponse);
        Assert.True(resStreamMessage.HasResponse);
        Assert.True(resStreamMessage.HasStream);
    }

    [Fact]
    public void should_store_metadata_and_format_to_string_as_name()
    {
        var tags = new[] { new Tag("tag", 1) };
        var fields = new[] { new MessageField("value", typeof(int), tags) };
        var message = new MessageType(
            "Snapshot",
            uint.MaxValue,
            ushort.MaxValue,
            Role.Provider,
            uint.MaxValue,
            null,
            tags,
            fields,
            isSnapshot: true
        );

        Assert.Equal("Snapshot", message.Name);
        Assert.Equal("Snapshot", message.ToString());
        Assert.Equal(uint.MaxValue, message.Id);
        Assert.Equal(ushort.MaxValue, message.Since);
        Assert.Equal(Role.Provider, message.Sender);
        Assert.Equal(uint.MaxValue, message.Limit);
        Assert.True(message.IsSnapshot);
        Assert.Same(fields[0], Assert.Single(message.Fields));
    }

    [Fact]
    public void should_expose_empty_read_only_fields_and_tags_by_default()
    {
        var message = new MessageType("Empty", 0, 0, Role.Client, 0, null);

        Assert.Empty(message.Fields);
        Assert.Empty(message.Tags);
        Assert.True(((IList<MessageField>)message.Fields).IsReadOnly);
        Assert.True(((IList<Tag>)message.Tags).IsReadOnly);
    }

    [Fact]
    public void should_create_fields_for_nullable_reference_and_value_types()
    {
        var reference = MessageField.Create<string?>("text", [new Tag("t")]);
        var value = MessageField.Create<int?>("number", []);

        Assert.Equal(typeof(string), reference.Type);
        Assert.Equal(typeof(int?), value.Type);
        Assert.Equal("text", reference.Name);
        Assert.Single(reference.Tags);
        Assert.Empty(value.Tags);
    }

    [Fact]
    public void should_find_first_field_with_exact_case_tag_or_null()
    {
        var first = new MessageField("a", typeof(int), [new Tag("key")]);
        var second = new MessageField("b", typeof(int), [new Tag("key")]);
        IReadOnlyList<MessageField> fields =
        [
            new MessageField("plain", typeof(int)),
            first,
            second,
        ];

        Assert.Same(first, MessageField.FindByTag(fields, "key"));
        Assert.Null(MessageField.FindByTag(fields, "KEY"));
        Assert.Null(MessageField.FindByTag(fields, "missing"));
        Assert.Null(MessageField.FindByTag(Array.Empty<MessageField>(), "key"));
    }
}
