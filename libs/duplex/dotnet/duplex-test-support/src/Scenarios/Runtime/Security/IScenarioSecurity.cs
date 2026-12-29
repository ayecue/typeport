using System.Text.Json.Nodes;

namespace Typeport.Duplex.TestSupport;

/// <summary>Implemented by the security tests, so this project does not depend on the security package.</summary>
internal interface IScenarioSecurity
{
    ITransportSecurity Create(Role role, JsonObject settings);
}
