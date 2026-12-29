using Typeport.Duplex.TestSupport.Hooks.Provider;
using Typeport.Duplex.TestSupport.Measure.Provider;
using Typeport.Duplex.TestSupport.Releases;
using Typeport.Duplex.TestSupport.Units;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

using Unit = Typeport.Duplex.TestSupport.Units.Unit;

public class ImportTests
{
    [Fact]
    public void should_write_an_imported_type_at_the_minor_of_its_schema_that_the_protocol_minor_imports()
    {
        var normalize = new Normalize(new Length(3, Unit.Inch, 2));
        var writer = new BinaryWriter { Minor = 0 };

        NormalizeCodec.Write(writer, normalize);

        var reader = new BinaryReader(writer.ToArray()) { Minor = 0 };
        var read = NormalizeCodec.Read(reader);

        Assert.Equal(
            (3u, Unit.Inch, (byte)2),
            (read.Length.Value, read.Length.Unit, read.Length.Precision)
        );
        Assert.Equal(0, writer.Minor);
    }

    [Fact]
    public void should_read_the_types_of_a_schema_imported_under_an_alias()
    {
        var notification = new InstallationStatus(
            new Installation(
                new ReleaseTag.Exact("hook/v2.0.0"),
                new ReleaseTag.Label("hook/v1.0.0"),
                Channel.Nightly,
                [new Release(new ReleaseTag.Latest(), Channel.Stable)]
            )
        );
        var writer = new BinaryWriter();

        InstallationStatusCodec.Write(writer, notification);

        var read = InstallationStatusCodec.Read(new BinaryReader(writer.ToArray())).Installation;
        var release = Assert.Single(read.Releases);

        Assert.Equal("hook/v2.0.0", Assert.IsType<ReleaseTag.Exact>(read.Tag).Name);
        Assert.Equal("hook/v1.0.0", Assert.IsType<ReleaseTag.Label>(read.Previous).Value);
        Assert.Equal(Channel.Nightly, read.Channel);
        Assert.IsType<ReleaseTag.Latest>(release.Tag);
        Assert.Equal(Channel.Stable, release.Channel);
    }

    [Fact]
    public void should_read_a_union_variant_with_fields_of_an_imported_union()
    {
        var writer = new BinaryWriter();

        HookChangeCodec.Write(writer, new HookChange.Install(new ReleaseTag.Exact("hook/v2.0.0")));

        var read = Assert.IsType<HookChange.Install>(
            HookChangeCodec.Read(new BinaryReader(writer.ToArray()))
        );

        Assert.Equal("hook/v2.0.0", Assert.IsType<ReleaseTag.Exact>(read.Tag).Name);
        Assert.Null(read.Channel);
    }
}
