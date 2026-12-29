using System.Net;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Tests.Support;

internal static class HttpSetup
{
    internal const string TransportId = "0123456789abcdef0123456789abcdef";

    internal static readonly Uri Address = new("http://localhost/api/?key=1");
    internal static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(5);

    internal static HttpResponseMessage Respond(byte[] body)
    {
        var response = new HttpResponseMessage(HttpStatusCode.OK)
        {
            Content = new ByteArrayContent(body),
        };
        response.Content.Headers.ContentType = new(Headers.Binary);
        response.Headers.Add(Headers.Transport, TransportId);
        return response;
    }
}
