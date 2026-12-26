using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Security.Tests.Support;

internal sealed class ScenarioSecurity : IScenarioSecurity
{
    public ITransportSecurity Create(Role role, JsonObject settings)
    {
        var trustedKeys = settings["trusts"]
            ?.AsArray()
            .Select(identity => NoiseSecurity.DerivePublicKey(ParseIdentity(identity!)))
            .ToArray();
        return SecuritySetup.UseZeroFixtureKeys(
            new NoiseSecurity(
                role == Role.Client ? SecurityRole.Initiator : SecurityRole.Responder,
                settings["identity"] is JsonNode identity ? ParseIdentity(identity) : null,
                trustedKeys == null ? null : NoiseSecurity.CreatePinnedKeyVerifier(trustedKeys),
                settings["signsBatches"]?.GetValue<bool>() == true
            )
        );
    }

    private static byte[] ParseIdentity(JsonNode value) =>
        SecuritySetup.CreateIdentity(value.GetValue<byte>());
}
