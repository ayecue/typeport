using System.Diagnostics;
using OpenTelemetry;
using OpenTelemetry.Trace;

namespace Typeport.Duplex.OpenTelemetry.Tests.Support;

internal static class TraceCapture
{
    public static TracerProvider CreateProvider(List<Activity> spans) =>
        Sdk.CreateTracerProviderBuilder()
            .AddSource("typeport.duplex")
            .AddInMemoryExporter(spans)
            .Build();
}
