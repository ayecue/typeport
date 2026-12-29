using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

using Client = Typeport.Duplex.TestSupport.Calculator.Client;
using Login = Typeport.Duplex.TestSupport.Login.Provider.Login;
using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

public class ProtocolTests
{
    [Fact]
    public void should_bind_the_exact_generated_catalog_and_segments()
    {
        var binding = Client.Calculation.Binding;
        Assert.Same(Client.Calculation.Definition, binding.Definition);
        Assert.Equal(Capabilities.Persistent, binding.Definition.RequiredCapabilities);
        Assert.Equal(Capabilities.None, Login.Definition.RequiredCapabilities);
        Assert.Equal(Client.Add.MessageType.Id, Provider.Add.MessageType.Id);
        Assert.Same(Client.Add.MessageType, binding.GetMessage(Client.Add.MessageType).Type);
        Assert.Throws<ArgumentException>(() => binding.GetMessage(Provider.Add.MessageType));
        Assert.Throws<ArgumentException>(() =>
            binding.GetPayload(Provider.AddCodec.ResponseEndPayload)
        );
        Assert.Throws<ArgumentException>(() =>
            FixtureSetup.CopyBinding(Provider.Calculation.Definition, binding)
        );
        Assert.Throws<ArgumentException>(() =>
            ExchangeOperations.Create<Unit, Unit, Unit, Unit, int>(Client.Add.MessageType.Exchange!)
        );
        Assert.Throws<ArgumentException>(() =>
            ExchangeOperations.Create<Unit, Unit, Unit, Unit, Client.Quotient>(
                Client.Divide.MessageType.Exchange!
            )
        );
    }

    [Fact]
    public void should_include_the_start_items_and_end_of_both_streams()
    {
        var request = new StreamType(
            new PayloadType<string>("RequestStart"),
            new PayloadType<int>("RequestItem"),
            new PayloadType<long>("RequestEnd"),
            0,
            null,
            null
        );
        var response = new StreamType(
            new PayloadType<string>("ResponseStart"),
            new PayloadType<int>("ResponseItem"),
            new PayloadType<long>("ResponseEnd"),
            0,
            null,
            null
        );
        var failure = new PayloadType<bool>("Failure");
        var exchange = new ExchangeType(null, request, response, null, failure);
        var message = new MessageType("Transfer", 0, 0, Role.Client, 200, exchange);
        var protocol = new ProtocolDefinition(
            "Example",
            1,
            new(1, 0),
            new(1, 0),
            [],
            [
                [],
                [message],
            ],
            null,
            []
        );
        Assert.Equal(
            [
                request.Start,
                request.Item,
                request.End,
                response.Start,
                response.Item,
                response.End,
                failure,
            ],
            protocol.GetPayloads()
        );
        Assert.Throws<ArgumentException>(() =>
            ExchangeOperations.Create<int, Unit, string, int, long, bool>(exchange)
        );
    }

    [Fact]
    public void should_require_every_message_and_payload_operation()
    {
        foreach (var binding in new[] { Client.Calculation.Binding, Login.Binding })
        {
            var definition = binding.Definition;
            var messages = definition
                .Messages.SelectMany(row => row)
                .Select(binding.GetMessage)
                .ToArray();
            var payloads = definition.GetPayloads().Select(binding.GetPayload).ToArray();
            Assert.Throws<ArgumentException>(() =>
                new ProtocolBinding(definition, messages.Skip(1), payloads)
            );
            foreach (var segment in payloads)
            {
                var incomplete = payloads.Where(operation => operation != segment);
                Assert.Throws<ArgumentException>(() =>
                    new ProtocolBinding(definition, messages, incomplete)
                );
            }
            var copy = new ProtocolBinding(definition, messages, payloads);
            var first = messages[0];
            var payload = payloads[0];
            Array.Clear(messages);
            Array.Clear(payloads);
            Assert.Same(first, copy.GetMessage(first.Type));
            Assert.Same(payload, copy.GetPayload(payload.Type));
        }
    }

    [Theory]
    [InlineData("Confirm")]
    [InlineData("Log")]
    [InlineData("Sum.MessageItem")]
    [InlineData("Sum.ResponseEnd")]
    [InlineData("Count.ResponseStart")]
    [InlineData("Count.ResponseItem")]
    [InlineData("Count.ResponseEnd")]
    [InlineData("Divide.Failure")]
    [InlineData("Login.Open")]
    [InlineData("Login.Ack")]
    [InlineData("Login.Refusal")]
    public void should_refuse_unsupported_segments_before_attachment(string name)
    {
        var hub = TransportSetup.CreateHub(() => 0);
        var transport = new Transport(hub, new MemoryDriver());
        var options = new ChannelOptions
        {
            Codec = new MarkerPayloadCodec { UnsupportedName = name },
            WithoutHealthCheck = true,
        };
        var error = Assert.Throws<ArgumentException>(() =>
        {
            if (name.StartsWith("Login.", StringComparison.Ordinal))
                _ = new TestSupport.Login.Provider.ServiceChannel(
                    transport,
                    new TestSupport.Login.Provider.ServiceRouter(),
                    options
                );
            else
                _ = new Client.UserChannel(transport, new Client.UserRouter(), options);
        });
        Assert.Contains(name, error.Message);
        Assert.Null(transport.Endpoints.Find(Login.Definition.ChannelId, Role.Provider));
        Assert.Null(transport.Endpoints.Find(Client.Calculation.Definition.ChannelId, Role.Client));
    }
}
