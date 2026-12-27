using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests;

public abstract class DeliverySubmissionSetup : RouteSetup
{
    private protected readonly SelectionStrategy strategy = new();
    private protected readonly EndpointRoute.DeliveryTarget target;

    private protected DeliverySubmissionSetup()
    {
        var route = AttachRoute(1);
        var type = new MessageType("Position", 0, 0, Role.Client, 100, null);
        transport.RegisterStrategy(strategy);
        route.Bind<SelectionStrategy, int>(1, type, 100, () => true);
        target = route.GetDeliveryTarget(1, type);
    }
}
