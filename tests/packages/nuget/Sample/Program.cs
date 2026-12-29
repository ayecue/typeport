using Sample.Migrations;
using Typeport.Typecast.Json.Read;

const string fields = """
    "seed":"test","limits":{"tagsPerLine":null},"channels":[],"aliases":{},"output":null
    """;
var defaults = DaemonCodec.Read(JsonReader.Parse("{" + fields + "}"));
var explicitPort = DaemonCodec.Read(JsonReader.Parse("{" + fields + ",\"daemonPort\":0}"));
if (defaults.DaemonPort != 41741 || explicitPort.DaemonPort != 0)
    throw new System.Exception("daemonPort must default only when absent");

System.Console.WriteLine(RoundTrip.Run());
