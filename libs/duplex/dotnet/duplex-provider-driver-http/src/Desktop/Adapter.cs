#nullable enable
using System.Threading.Tasks;
using Microsoft.AspNetCore.Http;
using Microsoft.AspNetCore.Http.Features;

namespace Typeport.Duplex.Provider.Driver.Http;

public sealed partial class HttpProvider
{
    public Task HandleAsync(HttpContext context)
    {
        context.Features.Get<IHttpResponseBodyFeature>()?.DisableBuffering();
        return HandleAsync(new Adapter(context), context.RequestAborted);
    }

    private sealed class Adapter : HttpExchange
    {
        private readonly HttpContext context;

        internal Adapter(HttpContext context) => this.context = context;

        public override string Method => context.Request.Method;
        public override string Path =>
            context.Request.PathBase.Add(context.Request.Path).Value ?? "";
        public override long? ContentLength => context.Request.ContentLength;
        public override System.IO.Stream Input => context.Request.Body;
        public override System.IO.Stream Output => context.Response.Body;
        public override bool ResponseStarted => context.Response.HasStarted;
        public override int StatusCode
        {
            set => context.Response.StatusCode = value;
        }

        public override string? GetHeader(string name) =>
            context.Request.Headers.TryGetValue(name, out var values) ? values.ToString() : null;

        public override void SetHeader(string name, string value) =>
            context.Response.Headers[name] = value;
    }
}
