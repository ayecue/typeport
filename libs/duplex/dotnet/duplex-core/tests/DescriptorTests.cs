using System.Reflection;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex.Tests;

public class DescriptorTests
{
    [Fact]
    public void should_keep_the_core_independent_of_other_runtimes_and_binary_codecs()
    {
        var dependencies = typeof(ProtocolDefinition).Assembly.GetReferencedAssemblies();
        Assert.DoesNotContain(
            dependencies,
            dependency =>
                dependency.Name!.StartsWith("Typeport.Duplex.", StringComparison.Ordinal)
                || dependency.Name is "Typeport.Typecast.Binary" or "Typeport.Typecast.Stream"
        );
    }

    [Fact]
    public void should_copy_nested_metadata_before_exposing_read_only_views()
    {
        int[] values = [42];
        var attributes = new Dictionary<string, object?> { ["numbers"] = values };
        Tag[] tags = [new("example", attributes)];
        MessageField[] fields = [new("name", typeof(string), tags)];
        var message = new MessageType("Log", 0, 0, Role.Client, 200, null, tags, fields);
        MessageType[][] messages =
        [
            [],
            [message],
        ];
        VersionInfo[] versions = [new(42, null, false)];
        Flavour[] flavours = [new("tcp", null, 300)];
        var definition = new ProtocolDefinition(
            "Example",
            1,
            new(1, 0),
            new(1, 0),
            versions,
            messages,
            null,
            flavours,
            tags
        );

        values[0] = 0;
        attributes.Clear();
        tags[0] = new("other");
        fields[0] = new("other", typeof(int));
        messages[1][0] = new MessageType("Add", 1, 0, Role.Client, 200, null);
        messages[1] = [];
        versions[0] = new(0, null, true);
        flavours[0] = new("udp", null, 0);

        Assert.Same(message, Assert.Single(definition.Messages[1]));
        Assert.Equal(42u, definition.GetVersion(0)!.Fingerprint);
        Assert.Equal(300u, definition.Flavours["tcp"].MaxMessage);
        Assert.Equal("name", Assert.Single(message.Fields).Name);
        foreach (var list in new[] { definition.Tags, message.Tags, message.Fields[0].Tags })
        {
            var tag = Assert.Single(list);
            Assert.Equal("example", tag.Name);
            var data = Assert.IsAssignableFrom<IDictionary<string, object?>>(tag.Value);
            var items = Assert.IsAssignableFrom<IList<object?>>(data["numbers"]);
            Assert.Equal(42, Assert.Single(items));
            Assert.Throws<NotSupportedException>(() => items[0] = 0);
            Assert.Throws<NotSupportedException>(() => data.Clear());
            Assert.Throws<NotSupportedException>(() => ((IList<Tag>)list).Clear());
        }
        Assert.Throws<NotSupportedException>(() =>
            ((IList<MessageType>)definition.Messages[1]).Clear()
        );
        Assert.Throws<NotSupportedException>(() =>
            ((IList<VersionInfo>)definition.Versions).Clear()
        );
        Assert.Throws<NotSupportedException>(() =>
            ((IDictionary<string, Flavour>)definition.Flavours).Clear()
        );
        Assert.Throws<NotSupportedException>(() => ((IList<MessageField>)message.Fields).Clear());
    }

    [Fact]
    public void should_keep_codec_and_factory_dependencies_out_of_descriptors()
    {
        Type[] types =
        [
            typeof(ProtocolDefinition),
            typeof(Message),
            typeof(MessageType),
            typeof(MessageField),
            typeof(HandshakeType),
            typeof(ExchangeType),
            typeof(StreamType),
            typeof(PayloadType),
            typeof(PayloadType<int>),
        ];
        const BindingFlags flags =
            BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
        foreach (var type in types)
        {
            var members = type.GetMethods(flags)
                .Cast<MethodBase>()
                .Concat(type.GetConstructors(flags));
            var signatures = members
                .SelectMany(method => method.GetParameters())
                .Select(parameter => parameter.ParameterType)
                .Concat(type.GetFields(flags).Select(field => field.FieldType))
                .Concat(type.GetMethods(flags).Select(method => method.ReturnType));
            foreach (var dependency in signatures)
            {
                Assert.False(typeof(Delegate).IsAssignableFrom(dependency));
                Assert.DoesNotContain("Typecast.Binary", dependency.ToString());
                Assert.NotEqual("Typeport.Duplex.IExchangeFactory", dependency.FullName);
                Assert.NotEqual("Typeport.Duplex.IPayloadCodec", dependency.FullName);
                Assert.NotEqual("Typeport.Duplex.ProtocolBinding", dependency.FullName);
            }
        }
    }
}
