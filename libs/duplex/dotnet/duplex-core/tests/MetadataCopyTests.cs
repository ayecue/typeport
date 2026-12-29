using System.Collections;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex.Tests;

public sealed class MetadataCopyTests
{
    [Fact]
    public void should_expose_nested_values_as_read_only_copies_isolated_from_source()
    {
        var leaf = new Dictionary<string, object?> { ["count"] = 1 };
        var list = new List<object?> { leaf };
        var root = new Dictionary<string, object?> { ["list"] = list };
        Tag[] tags = [new Tag("meta", root)];
        var field = new MessageField("field", typeof(int), tags);

        leaf["count"] = 99;
        list.Add("extra");
        root.Clear();
        tags[0] = new Tag("other");

        var tag = Assert.Single(field.Tags);
        Assert.Equal("meta", tag.Name);
        var copiedRoot = Assert.IsAssignableFrom<IDictionary<string, object?>>(tag.Value);
        Assert.Single(copiedRoot);
        var copiedList = Assert.IsAssignableFrom<IList<object?>>(copiedRoot["list"]);
        Assert.Single(copiedList);
        var copiedLeaf = Assert.IsAssignableFrom<IDictionary<string, object?>>(copiedList[0]);
        Assert.Equal(1, copiedLeaf["count"]);

        Assert.Throws<NotSupportedException>(() => copiedRoot.Clear());
        Assert.Throws<NotSupportedException>(() => copiedList.Clear());
        Assert.Throws<NotSupportedException>(() => copiedLeaf.Clear());
        Assert.Throws<NotSupportedException>(() => ((IList<Tag>)field.Tags).Clear());
    }

    [Fact]
    public void should_preserve_primitive_enum_string_and_null_tag_values()
    {
        object?[] values = [null, Role.Provider, "text", 123.45m, 'c', true, 42L];
        Tag[] tags = values.Select((value, index) => new Tag($"t{index}", value)).ToArray();

        var message = new MessageType("M", 0, 0, Role.Client, 10, null, tags);

        for (var index = 0; index < values.Length; index++)
        {
            Assert.Equal(values[index], message.Tags[index].Value);
        }
    }

    [Fact]
    public void should_copy_enumerable_tag_values_into_read_only_list()
    {
        int[] source = [1, 2, 3];
        var field = new MessageField("field", typeof(int), [new Tag("numbers", source)]);

        source[0] = 99;

        var list = Assert.IsAssignableFrom<IList>(field.Tags[0].Value);
        Assert.Equal(3, list.Count);
        Assert.Equal(1, (int)list[0]!);
        Assert.True(list.IsReadOnly);
        Assert.Throws<NotSupportedException>(() => list[0] = 0);
    }

    [Fact]
    public void should_throw_argument_exception_for_unsupported_top_level_tag_value()
    {
        var error = Assert.Throws<ArgumentException>(() =>
            new MessageField("field", typeof(int), [new Tag("bad", new object())])
        );

        Assert.Equal("Unsupported tag value: System.Object.", error.Message);
    }

    [Fact]
    public void should_validate_nested_tag_values_and_reject_unsupported_type()
    {
        var nestedMap = new Dictionary<string, object?> { ["when"] = new DateTime(2020, 1, 2) };

        var error = Assert.Throws<ArgumentException>(() =>
            new MessageField("field", typeof(int), [new Tag("bad", nestedMap)])
        );

        Assert.Equal("Unsupported tag value: System.DateTime.", error.Message);
    }
}
