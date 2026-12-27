#nullable enable
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Protocol;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ChannelSetup
{
    public ChannelSetup(
        Transport transport,
        ProtocolBinding binding,
        Role role,
        Router router,
        ChannelOptions? options,
        ISendPolicy<MessageType> policy
    )
    {
        transport.Hub.VerifyOwner();
        var protocol = binding.Definition;
        var route = new EndpointRoute(
            transport,
            protocol.ChannelId,
            role,
            protocol.RequiredCapabilities
        );
        SupportedCore.Check(protocol);
        protocol.Flavours.TryGetValue(route.DriverName, out var flavour);
        var settings = new ChannelSettings(
            options ?? new ChannelOptions(),
            flavour,
            role,
            route.StreamWindow,
            binding
        );
        var catalog = new MessageCatalog(protocol, role);
        Output = new FrameOutput(route);
        var retry = Output.Retry;
        var controls = new ControlWriter(Output);
        var rejections = new RejectionWriter(Output, settings.MaxMessage);
        Sender = new NotificationSender(
            settings,
            policy,
            protocol.Version.Minor,
            Output,
            retry,
            rejections
        );

        var limits = new FrameLimits(settings.MaxMessage, Sender, route.Dispatch);
        var fragments = new FragmentReceiver(route.Dispatch, limits);
        Lifecycle = new ChannelLifecycle(
            transport,
            protocol.ChannelId,
            role,
            new HealthMonitor(settings.HealthCheck),
            Output,
            controls,
            Sender,
            retry,
            fragments,
            Events,
            settings.Observer
        );
        Sender.Attach(Lifecycle, transport.Hub);
        Delivery = new DeliveryBinding(Lifecycle, policy, settings, Output, transport);

        var body = new BodyReader(settings);
        var notifications = new NotificationDispatch(Lifecycle, body, router, Lifecycle.Monitor);
        var requests = new RequestDispatch(body, router);
        var dispatcher = new FrameDispatcher(
            Lifecycle,
            catalog,
            route.Dispatch,
            notifications,
            requests,
            Sender
        );
        var receiver = new SliceReceiver(
            Lifecycle,
            fragments,
            limits,
            dispatcher,
            route.RecordMalformedSlice
        );
        Endpoint = new ChannelEndpoint(route, protocol, Lifecycle, receiver);
        Settings = settings;
    }

    public FrameOutput Output { get; }

    public NotificationSender Sender { get; }

    public ChannelEventSource Events { get; } = new ChannelEventSource();

    public ChannelLifecycle Lifecycle { get; }

    public DeliveryBinding Delivery { get; }

    public ChannelEndpoint Endpoint { get; }

    public ChannelSettings Settings { get; }
}
