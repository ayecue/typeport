using Typeport.Typecast.TestSupport.Termbase.MinorsSchema;
using Typeport.Typecast.TestSupport.Termbase.SceneSchema;
using Xunit;
using static Typeport.Typecast.TestSupport.Support.TermbaseCodecFixture;

namespace Typeport.Tests.Typecast;

public class TermbaseTests
{
    [Fact]
    public void should_exchange_scene_and_minors_termbase_text_with_rust()
    {
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        var fixtures = Path.Combine(TypecastVectorLoader.FindRepoRoot(), "tests/typecast/termbase");

        // When invoked during the second pass (TYPEPORT_EXCHANGE pointing to typescript/),
        // TS does not produce Termbase payloads, so fall back to the checked-in fixture files.
        string ReadInput(string exchangeFile, string fixtureFile)
        {
            if (folder != null)
            {
                var candidate = Path.Combine(folder, exchangeFile);
                if (File.Exists(candidate))
                    return File.ReadAllText(candidate);
            }
            return File.ReadAllText(Path.Combine(fixtures, fixtureFile));
        }

        var sceneText = ReadInput("scene.termbase", "Scene.termbase");
        var scene = Decode(SceneCodec.Read, sceneText);
        var encodedScene = Encode(writer => SceneCodec.Write(writer, scene));
        Assert.Equal(sceneText, encodedScene);

        var minor0Text = ReadInput("minors.0.termbase", "Minors.0.termbase");
        var minor0 = Decode(SampleCodec.Read, minor0Text, 0);
        var encodedMinor0 = Encode(writer => SampleCodec.Write(writer, minor0), 0);
        Assert.Equal(minor0Text, encodedMinor0);

        var minor1Text = ReadInput("minors.1.termbase", "Minors.1.termbase");
        var minor1 = Decode(SampleCodec.Read, minor1Text, 1);
        var encodedMinor1 = Encode(writer => SampleCodec.Write(writer, minor1), 1);
        Assert.Equal(minor1Text, encodedMinor1);

        if (folder != null && File.Exists(Path.Combine(folder, "scene.termbase")))
        {
            File.WriteAllText(Path.Combine(folder, "scene.dotnet.termbase"), encodedScene);
            File.WriteAllText(Path.Combine(folder, "minors.0.dotnet.termbase"), encodedMinor0);
            File.WriteAllText(Path.Combine(folder, "minors.1.dotnet.termbase"), encodedMinor1);
        }
    }
}
