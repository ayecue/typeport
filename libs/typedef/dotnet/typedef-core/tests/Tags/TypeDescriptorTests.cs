using Typeport.Typedef.Core.Tags;

namespace Typeport.Typedef.Core.Tests.Tags;

public sealed class TypeDescriptorTests
{
    [Fact]
    public void should_select_union_variant_by_exact_runtime_type()
    {
        var text = new VariantType("Text", typeof(string), [], []);
        var number = new VariantType("Number", typeof(int), [], []);
        var union = new UnionType("Value", [], [text, number]);

        Assert.Same(text, union.GetVariant("five"));
        Assert.Same(number, union.GetVariant(5));
    }

    [Fact]
    public void should_reject_subclass_instance_when_variant_declares_base_type()
    {
        var variant = new VariantType("Stream", typeof(Stream), [], []);
        var union = new UnionType("Source", [], [variant]);

        Assert.Throws<InvalidOperationException>(() => union.GetVariant(new MemoryStream()));
    }

    [Fact]
    public void should_throw_for_unlisted_variant_type()
    {
        var union = new UnionType("Value", [], [new VariantType("Int", typeof(int), [], [])]);

        Assert.Throws<InvalidOperationException>(() => union.GetVariant(5L));
    }

    [Fact]
    public void should_invoke_field_getter_and_find_fields_by_tag()
    {
        var plain = new FieldType("plain", typeof(string), [], instance => instance);
        var taggedField = new FieldType(
            "length",
            typeof(int),
            [new Tag("size")],
            instance => ((string)instance).Length
        );
        IReadOnlyList<FieldType> fields = [plain, taggedField];

        Assert.Equal(5, Assert.IsType<int>(taggedField.Get("hello")));
        Assert.Same(taggedField, FieldType.FindByTag(fields, "size"));
        Assert.Null(FieldType.FindByTag(fields, "SIZE"));
        Assert.Null(FieldType.FindByTag(Array.Empty<FieldType>(), "size"));
    }

    [Fact]
    public void should_pass_values_array_to_struct_factory()
    {
        var structType = new StructType("Pair", [], [], values => $"{values[0]}:{values[1]}");

        Assert.Equal("a:1", structType.Create(new object?[] { "a", 1 }));
    }

    [Fact]
    public void should_find_enum_member_at_uint_max_boundary()
    {
        var member = new MemberType("Max", uint.MaxValue, []);
        var enumType = new EnumType("Limit", [], [member, new MemberType("Zero", 0, [])]);

        Assert.Same(member, enumType.GetMember(uint.MaxValue));
        Assert.Null(enumType.GetMember(uint.MaxValue - 1));
    }

    [Fact]
    public void should_format_descriptor_to_string_as_name()
    {
        var member = new MemberType("Member", 1, []);
        var variant = new VariantType("Variant", typeof(int), [], []);

        Assert.Equal("Member", member.ToString());
        Assert.Equal("Variant", variant.ToString());
        Assert.Equal("Tagless", new EnumType("Tagless", [], []).ToString());
        Assert.Equal("Fields", new FieldType("Fields", typeof(int), [], _ => null).ToString());
    }
}
