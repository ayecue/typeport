using Microsoft.AspNetCore.Http;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Tests.Support;

internal static class RequestSetup
{
    internal static DefaultHttpContext CreateRequest(
        string method,
        string path = "/duplex",
        string? id = null,
        byte[]? body = null
    )
    {
        var context = new DefaultHttpContext();
        context.Request.Method = method;
        context.Request.Path = path;
        context.Request.Body = new MemoryStream(body ?? [2, 1, 0]);
        context.Request.Headers[Headers.Received] = "0";
        if (id != null)
            context.Request.Headers[Headers.Transport] = id;
        context.Response.Body = new MemoryStream();
        return context;
    }
}
