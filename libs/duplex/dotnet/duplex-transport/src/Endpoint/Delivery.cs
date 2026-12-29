#nullable enable
using System;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Integration;

public sealed partial class EndpointRoute
{
    private void VerifyDelivery()
    {
        transport.Hub.VerifyOwner();
        if (!CanWrite)
            throw ChannelException.CreateUnavailable();
    }

    public void Bind<TStrategy, TOptions>(
        uint connection,
        MessageType type,
        TOptions options,
        Func<bool> isCurrent
    )
        where TStrategy : class, IDeliveryStrategy<TOptions>
    {
        VerifyDelivery();
        transport.Writer.Bind<TStrategy, TOptions>(
            GetRoute(connection),
            type,
            options,
            () => isCurrent() && CanWrite
        );
    }

    public DeliveryTarget GetDeliveryTarget(uint connection, MessageType type)
    {
        VerifyDelivery();
        return new DeliveryTarget(
            this,
            type,
            transport.Writer.GetBinding(GetRoute(connection), type)
        );
    }

    public bool Invalidate(uint connection, MessageType type, uint key)
    {
        VerifyDelivery();
        return transport.Writer.Invalidate(GetRoute(connection), type, key);
    }

    public void FlushDelivery(uint connection)
    {
        VerifyDelivery();
        transport.Writer.FlushDelivery(GetRoute(connection));
    }

    public readonly struct DeliveryTarget
    {
        private readonly EndpointRoute route;
        private readonly MessageType type;
        private readonly StrategyBinding binding;

        internal DeliveryTarget(EndpointRoute route, MessageType type, StrategyBinding binding)
        {
            this.route = route;
            this.type = type;
            this.binding = binding;
        }

        public int Limit => binding.Limit;

        public DeliveryStatus Submit(uint key, byte[] frame)
        {
            route.VerifyDelivery();
            return route.transport.Writer.SubmitDelivery(binding, type, key, frame);
        }
    }
}
