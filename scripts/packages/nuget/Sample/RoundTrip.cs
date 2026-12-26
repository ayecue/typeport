using Sample.Generated;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

public static class RoundTrip
{
    public static string Run()
    {
        var gauge = new Gauge(
            ruler: new Ruler(length: 3, marks: 7),
            unit: Unit.Inch,
            reading: new Reading.Measured(new Ruler(marks: 9))
        );
        var binary = new BinaryWriter();
        var json = new JsonWriter();
        GaugeCodec.Write(binary, gauge);
        GaugeCodec.Write(json, gauge);
        var fromBinary = GaugeCodec.Read(new BinaryReader(binary.ToArray()));
        var fromJson = GaugeCodec.Read(JsonReader.Parse(json.GetText()));
        if (fromBinary.Ruler.Marks != 7 || fromJson.Unit != Unit.Inch || fromJson.Label != "gauge")
            throw new System.Exception("the round trip changed the gauge");
        return json.GetText();
    }
}
