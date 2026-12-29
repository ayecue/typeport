using Typeport.Duplex.TestSupport.Sensor.Provider;
using Typeport.Typedef.Core.Tags;
using static Typeport.Duplex.TestSupport.TagSetup;

namespace Typeport.Duplex.Tests;

using Unit = Typeport.Duplex.TestSupport.Sensor.Provider.Unit;

public class TagTests
{
    [Fact]
    public void should_expose_the_tags_of_the_protocol_and_its_messages()
    {
        Assert.Equal(
            [("origin", (object?)"lab")],
            ToPairs(TestSupport.Sensor.Provider.Sensor.Definition.Tags)
        );
        Assert.Equal(
            [("origin", (object?)"probe"), ("number", 34u)],
            ToPairs(Reading.MessageType.Tags)
        );
        Assert.Equal([("number", (object?)1000u)], ToPairs(Calibrate.MessageType.Tags));
        Assert.Empty(Silence.MessageType.Tags);
    }

    [Fact]
    public void should_expose_the_tags_of_message_fields_in_their_order()
    {
        var fields = Reading
            .MessageType.Fields.Select(field => (field.Name, ToPairs(field.Tags).ToList()))
            .ToList();

        Assert.Equal(
            ["value", "station", "labels", "position", "shape", "unit", "note"],
            fields.Select(field => field.Name)
        );
        Assert.Equal(
            [("alias", (object?)"value"), ("alias", "measurement"), ("weight", 0.5)],
            fields[0].Item2
        );
        Assert.Equal([("recipient", (object?)null), ("offset", -3L)], fields[1].Item2);
        Assert.Equal([("sorted", (object?)true)], fields[2].Item2);
        Assert.Equal(
            "station",
            MessageField.FindByTag(Reading.MessageType.Fields, "recipient")?.Name
        );
    }

    [Fact]
    public void should_expose_the_tags_of_types_variants_and_members()
    {
        Assert.Equal([("kind", (object?)Kind.Plain)], ToPairs(Position.StructType.Tags));
        Assert.Equal([("kind", (object?)Kind.Sum)], ToPairs(Shape.UnionType.Tags));
        Assert.Equal([("kind", (object?)Kind.Plain)], ToPairs(UnitCodec.EnumType.Tags));
        Assert.Empty(KindCodec.EnumType.Tags);
        Assert.Equal(
            [("alias", (object?)"celsius"), ("marker", (int)'C')],
            ToPairs(UnitCodec.EnumType.GetMember(1)!.Tags)
        );
        Assert.Equal(
            [("alias", (object?)"dot")],
            ToPairs(Shape.UnionType.GetVariant(new Shape.Point()).Tags)
        );
        Assert.Equal(
            [("recipient", (object?)null)],
            ToPairs(Shape.UnionType.GetVariant(new Shape.Box(1, 2)).Fields[0].Tags)
        );
    }

    [Fact]
    public void should_read_and_make_a_message_by_its_fields()
    {
        var message = new Reading(
            1.5,
            3,
            ["north"],
            new Position(1, 2),
            new Shape.Box(4, 5),
            Unit.Kelvin
        );

        var operations = TestSupport.Sensor.Provider.Sensor.Binding.GetMessage(Reading.MessageType);
        object?[] values = Reading
            .MessageType.Fields.Select((_, index) => operations.GetField(message, index))
            .ToArray();
        var copy = (Reading)operations.Create(values);

        Assert.Equal(
            new object?[]
            {
                1.5,
                3u,
                message.Labels,
                message.Position,
                message.Shape,
                Unit.Kelvin,
                null,
            },
            values
        );
        Assert.Equal(
            (message.Value, message.Station, message.Unit, message.Note),
            (copy.Value, copy.Station, copy.Unit, copy.Note)
        );
        Assert.Same(message.Position, copy.Position);
    }

    [Fact]
    public void should_make_a_struct_by_its_fields()
    {
        var position = (Position)Position.StructType.Create([3f, 4f]);

        Assert.Equal((3f, 4f), (position.Across, position.Down));
        Assert.Equal(3f, Position.StructType.Fields[0].Get(position));
    }
}
