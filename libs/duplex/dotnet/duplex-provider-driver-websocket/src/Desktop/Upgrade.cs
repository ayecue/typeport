#nullable enable
using System;
using System.Net;
using Microsoft.AspNetCore.Http;
using Microsoft.AspNetCore.Http.Features;
using Microsoft.Net.Http.Headers;

namespace Typeport.Duplex.Internal.Provider.Driver.WebSocket;

using Typeport.Duplex.Provider.Driver.WebSocket;

internal static class UpgradeRequest
{
    /// <summary>Returns the status that refuses the request, or null to accept it.</summary>
    public static HttpStatusCode? FindRefusal(HttpContext context, UpgradePolicy policy)
    {
        var request = context.Request;
        var path = request.PathBase.Add(request.Path).Value ?? "";
        // Repeated headers join to a value that matches no single origin.
        string? origin =
            request.Headers.Origin.Count == 0 ? null : request.Headers.Origin.ToString();
        var refusal = policy.FindRefusal(path, origin, request.Headers.Host);
        if (refusal != null || context.WebSockets.IsWebSocketRequest)
            return refusal;
        VerifyMiddleware(context);
        context.Response.Headers[HeaderNames.Upgrade] = "websocket";
        return HttpStatusCode.UpgradeRequired;
    }

    private static void VerifyMiddleware(HttpContext context)
    {
        if (
            context.Features.Get<IHttpUpgradeFeature>()?.IsUpgradableRequest == true
            && context.Features.Get<IHttpWebSocketFeature>() == null
        )
            throw new InvalidOperationException(
                "call UseWebSockets before the WebSocket listener handles requests"
            );
    }
}
