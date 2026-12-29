using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public class CoreInternalsTests
{
    [Fact]
    public void should_list_the_internal_constructor_of_a_public_nested_type()
    {
        var fixture = new CoreInternalsSetup();
        const string target = "Typeport.Duplex.Integration.EndpointRoute+DeliveryTarget";
        Assert.DoesNotContain(target, fixture.references);
        Assert.Contains(
            $"{target}: Void .ctor(Typeport.Duplex.Integration.EndpointRoute, Typeport.Duplex.MessageType, Typeport.Duplex.Internal.Network.StrategyBinding)",
            fixture.references
        );
        Assert.DoesNotContain($"{target}: Int32 get_Limit()", fixture.references);
    }

    [Fact]
    public void should_list_only_the_referenced_overload()
    {
        var fixture = new CoreInternalsSetup();
        Assert.Contains(
            "Typeport.Duplex.Internal.Scheduler.HubRunner: Boolean RunReadyWork()",
            fixture.references
        );
        Assert.DoesNotContain(
            "Typeport.Duplex.Internal.Scheduler.HubRunner: Boolean RunReadyWork(Int32, System.TimeSpan)",
            fixture.references
        );
    }

    [Fact]
    public void should_list_the_internal_overload_of_a_public_type()
    {
        var fixture = new CoreInternalsSetup();
        Assert.Equal(
            [
                "Typeport.Duplex.Hub: Void .ctor(System.Func`1[System.Int64], System.Func`1[System.Int64])",
            ],
            fixture.references.Where(name => name.StartsWith("Typeport.Duplex.Hub: Void .ctor("))
        );
    }

    [Fact]
    public void should_list_a_generic_method_by_its_definition()
    {
        var fixture = new CoreInternalsSetup();
        Assert.Contains(
            "Typeport.Duplex.Internal.Channel.SegmentReader: T Read[T](Typeport.Duplex.PayloadType)",
            fixture.references
        );
    }

    [Fact]
    public void should_check_definitions_from_each_runtime_assembly()
    {
        var error = Assert.Throws<InvalidOperationException>(() =>
            CoreReferenceCheck.VerifyDefinitions(typeof(CoreInternalsTests).Assembly, [])
        );
        var names = error.Message.Split('\n');
        Assert.Contains(typeof(ProtocolDefinition).FullName, names);
        Assert.Contains(typeof(Transport).FullName, names);
        Assert.Contains(typeof(DuplexChannel).FullName, names);
    }

    [Fact]
    public void should_omit_public_types_and_members()
    {
        var fixture = new CoreInternalsSetup();
        Assert.DoesNotContain("Typeport.Duplex.Hub", fixture.references);
        Assert.DoesNotContain(
            "Typeport.Duplex.Hub: Boolean Post(System.Action)",
            fixture.references
        );
    }

    [Fact]
    public void should_accept_exactly_the_permitted_references()
    {
        var fixture = new CoreInternalsSetup();
        var error = Record.Exception(() =>
            CoreReferenceCheck.VerifyReferences(
                typeof(CoreInternalsTests).Assembly,
                fixture.references
            )
        );

        Assert.Null(error);
    }

    [Fact]
    public void should_report_unpermitted_and_unused_references()
    {
        var fixture = new CoreInternalsSetup();
        var permitted = fixture.references[1..].Append("Typeport.Duplex.Unused").ToArray();

        var error = Assert.Throws<InvalidOperationException>(() =>
            CoreReferenceCheck.VerifyReferences(typeof(CoreInternalsTests).Assembly, permitted)
        );

        Assert.Equal(
            $"not permitted: {fixture.references[0]}\npermitted but unused: Typeport.Duplex.Unused",
            error.Message
        );
    }
}
