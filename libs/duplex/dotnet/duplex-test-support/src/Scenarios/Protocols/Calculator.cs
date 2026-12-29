using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.TestSupport;

using CalcV2 = Typeport.Duplex.TestSupport.Calculator.V2.Provider;
using Client = Typeport.Duplex.TestSupport.Calculator.Client;

internal sealed class CalculatorProtocol : ScenarioProtocol
{
    public override ProtocolBinding Binding => Calculation.Binding;

    public override ScenarioPeer CreatePeer(
        Role role,
        Transport transport,
        ScenarioSettings settings,
        JsonArray receivedMessages
    )
    {
        if (role == Role.Client)
            return new UserPeer(
                new Client.UserChannel(
                    transport,
                    new UserHandlers(settings, receivedMessages),
                    settings.CreateOptions()
                )
            );
        if (settings.Major == 2)
        {
            var options = new ProviderOptions(
                settings.CreateOptions(),
                settings.Migrates ? [new CalculatorMigration1Impl()] : null
            );
            return new CalculatorV2Peer(
                new CalcV2.CalculatorChannel(
                    transport,
                    new CalculatorV2ScenarioRouter(settings, receivedMessages),
                    options
                )
            );
        }
        return new CalculatorPeer(
            new CalculatorChannel(
                transport,
                new CalculatorScenarioRouter(settings, receivedMessages),
                settings.CreateOptions()
            )
        );
    }

    public override Message CreateMessage(string name, JsonNode? fields) =>
        name switch
        {
            "Log" => new Log((string)fields!["text"]!),
            "Add" => new Add(fields!["a"]!.GetValue<long>(), fields["b"]!.GetValue<long>()),
            "Divide" => new Divide(
                fields!["dividend"]!.GetValue<long>(),
                fields["divisor"]!.GetValue<long>(),
                fields["precision"]?.GetValue<byte>()
            ),
            "Reset" => new Reset(),
            "Count" => new Count(fields!["to"]!.GetValue<uint>()),
            "Sum" => new Sum(),
            "Confirm" => new Confirm((string)fields!["question"]!),
            "Progress" => new Progress(
                Enum.Parse<Phase>((string)fields!["phase"]!),
                null,
                [],
                new Dictionary<string, uint>(),
                default,
                fields["eta"]?.GetValue<double>()
            ),
            _ => throw new NotSupportedException($"no message {name}"),
        };

    public override void WriteSegment(
        FrameKind kind,
        string message,
        JsonNode value,
        BinaryWriter writer
    )
    {
        switch (kind, message)
        {
            case (FrameKind.ResponseEnd, "Add" or "Sum"):
            case (FrameKind.MessageItem, "Sum"):
                writer.WriteI64(value.GetValue<long>());
                break;
            case (FrameKind.ResponseEnd, "Divide"):
                QuotientCodec.Write(writer, ParseQuotient(value.AsObject()));
                break;
            case (FrameKind.ResponseEnd, "Confirm"):
                writer.WriteBool(value.GetValue<bool>());
                break;
            case (FrameKind.ResponseEnd, "Count"):
                writer.WriteU64(value.GetValue<ulong>());
                break;
            case (FrameKind.ResponseStart, "Count"):
                PhaseCodec.Write(writer, Enum.Parse<Phase>((string)value!));
                break;
            case (FrameKind.ResponseItem, "Count"):
                writer.WriteU32(value.GetValue<uint>());
                break;
            case (FrameKind.Failure, "Divide"):
                DivisionFailureCodec.Write(writer, Enum.Parse<DivisionFailure>((string)value!));
                break;
            default:
                throw CreateMissingSegment(kind, message);
        }
    }

    private static Quotient ParseQuotient(JsonObject value)
    {
        var (name, fields) = value.Single();
        return name switch
        {
            "Exact" => new Quotient.Exact(fields!["value"]!.GetValue<long>()),
            "WithRemainder" => new Quotient.WithRemainder(
                fields!["value"]!.GetValue<long>(),
                fields["remainder"]!.GetValue<long>()
            ),
            _ => throw new NotSupportedException($"no quotient {name}"),
        };
    }
}
