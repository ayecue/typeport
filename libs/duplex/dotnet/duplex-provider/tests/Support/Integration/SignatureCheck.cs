namespace Typeport.Duplex.Tests.Integration;

internal static class SignatureCheck
{
    internal static void VerifyType(Type type)
    {
        if (type.IsGenericParameter)
            return;
        if (type.HasElementType)
        {
            VerifyType(type.GetElementType()!);
            return;
        }
        Assert.DoesNotContain("Typeport.Duplex.Internal.", type.Namespace ?? "");
        Assert.DoesNotContain(
            type.Name,
            new[] { "TransportWriter", "FrameOutput", "EndpointTable", "ExchangeStore" }
        );
        foreach (var argument in type.GetGenericArguments())
            VerifyType(argument);
    }
}
