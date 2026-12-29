#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading.Tasks;

namespace Typeport.Duplex.OpenTelemetry;

/// <summary>Share one instance across hubs and dispose it after the last sample and request.</summary>
public sealed partial class DuplexTelemetry : IDisposable
{
    public const string Scope = "typeport.duplex";

    private readonly ActivitySource activities = new(Scope);

    /// <param name="method">A fixed operation name from the protocol.</param>
    /// <param name="kind">Client for outgoing calls, server for incoming calls, in either channel role.</param>
    /// <param name="parent">An application context. The default uses the ambient activity, if any.</param>
    public Activity? StartRequest(
        string method,
        ActivityKind kind,
        ActivityContext parent = default
    )
    {
        if (string.IsNullOrWhiteSpace(method))
            throw new ArgumentException("Supply a protocol method name.", nameof(method));
        if (kind is not (ActivityKind.Client or ActivityKind.Server))
            throw new ArgumentOutOfRangeException(nameof(kind));
        if (!activities.HasListeners())
            return null;
        return activities.StartActivity(
            Scope + ".request",
            kind,
            parent,
            new ActivityTagsCollection { { "rpc.method", method } }
        );
    }

    /// <summary>Recognizes declared failures via ICallResult unless isFailure supplies a classifier.</summary>
    public async Task<T> TraceRequestAsync<T>(
        string method,
        ActivityKind kind,
        Func<Task<T>> request,
        ActivityContext parent = default,
        Func<T, bool>? isFailure = null
    )
    {
        using var activity = StartRequest(method, kind, parent);
        try
        {
            var result = await request().ConfigureAwait(false);
            if (activity == null)
                return result;
            if (isFailure?.Invoke(result) ?? result is ICallResult { IsFailure: true })
                SetFailure(activity, "failure");
            else
                activity.SetStatus(ActivityStatusCode.Ok);
            return result;
        }
        catch (Exception error)
        {
            if (activity != null)
            {
                var reason = error is ChannelException channel
                    ? AttributeFormatter.GetReason(channel.Code)
                    : null;
                SetFailure(activity, reason ?? error.GetType().Name);
            }
            throw;
        }
    }

    private static void SetFailure(Activity activity, string type)
    {
        activity.SetStatus(ActivityStatusCode.Error);
        activity.SetTag("error.type", type);
    }

    public void Dispose()
    {
        activities.Dispose();
        meter.Dispose();
    }

    internal static KeyValuePair<string, object?> GetRoleTag(Role role) =>
        new(Scope + ".role", role == Role.Client ? "client" : "provider");
}
