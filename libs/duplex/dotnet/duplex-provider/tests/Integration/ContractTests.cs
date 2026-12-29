using System.Reflection;
using System.Runtime.CompilerServices;
using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests.Integration;

public sealed class ContractTests
{
    [Fact]
    public void should_keep_decision_types_and_their_handler_in_provider()
    {
        Assert.Null(typeof(Router).GetMethod(nameof(IConnectionHandler.ValidateAsync)));
        var provider = typeof(ProviderChannel).Assembly;
        Assert.Same(provider, typeof(ProviderRouter).Assembly);
        Assert.Same(provider, typeof(IConnectionHandler).Assembly);
        Assert.Same(provider, typeof(HandshakeValidationOutcome).Assembly);
        Assert.Same(provider, typeof(HandshakeDecision<,>).Assembly);
        Assert.IsAssignableFrom<IConnectionHandler>(new ServiceRouter());
        Assert.IsNotAssignableFrom<IConnectionHandler>(new CalculatorRouter());
    }

    [Fact]
    public void should_expose_no_writer_or_registration_internals_through_public_or_protected_signatures()
    {
        var channel = typeof(EndpointHandle).Assembly;
        var roles = new[] { "Typeport.Duplex.Client", "Typeport.Duplex.Provider" };
        Assert.DoesNotContain(
            channel.GetCustomAttributes<InternalsVisibleToAttribute>(),
            grant => roles.Contains(new AssemblyName(grant.AssemblyName).Name)
        );
        Assert.Empty(typeof(EndpointHandle).GetConstructors());
        var exported = channel
            .GetExportedTypes()
            .Where(type => type.Namespace == typeof(EndpointHandle).Namespace);
        foreach (var type in exported.Append(typeof(DuplexChannel)).Append(typeof(ProviderChannel)))
        {
            var flags =
                BindingFlags.Public
                | BindingFlags.NonPublic
                | BindingFlags.Instance
                | BindingFlags.Static
                | BindingFlags.DeclaredOnly;
            foreach (var member in type.GetMembers(flags).OfType<MethodBase>())
            {
                if (!member.IsPublic && !member.IsFamily && !member.IsFamilyOrAssembly)
                    continue;
                if (member is MethodInfo method)
                    SignatureCheck.VerifyType(method.ReturnType);
                foreach (var parameter in member.GetParameters())
                    SignatureCheck.VerifyType(parameter.ParameterType);
            }
        }
    }

    [Fact]
    public void should_bind_the_required_decision_handler_independently_of_the_message_router()
    {
        var fixture = new DecisionSetup();
        Assert.Throws<ArgumentException>(() =>
            new TestChannel(fixture.transport, Login.Binding, null)
        );
        var handler = new DecisionRouter
        {
            OnHandshake = (_, _) =>
                new(HandshakeDecision<Session, Denial>.Accept(new Session("hello"))),
        };
        Assert.Throws<ArgumentException>(() =>
            new TestChannel(fixture.transport, Calculation.Binding, handler)
        );
        var automatic = new TestChannel(fixture.transport, Calculation.Binding, null);
        fixture.hub.RunReadyWork();
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        Assert.NotNull(automatic.Connection);
        Assert.Equal(0, handler.OpenCount);
        var service = new TestChannel(fixture.transport, Login.Binding, handler);
        fixture.hub.RunReadyWork();
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        Assert.NotNull(service.Connection);
        Assert.Equal(1, handler.OpenCount);
    }
}
