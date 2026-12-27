using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Typecast.Binary.Errors;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Tests.Duplex;

public class DivisionTests
{
    [Fact]
    public void should_decode_the_division_request_and_encode_the_remainder()
    {
        Assert.Equal(2_475_695_100u, Calculation.Definition.Versions[1].Fingerprint);
        Assert.Equal(2u, Divide.MessageType.Id);
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        byte[] bytes =
            folder == null
                ? [0xda, 4, 6, 1, 12]
                : File.ReadAllBytes(Path.Combine(folder, "divide.bin"));
        var reader = new BinaryReader(bytes);
        var request = DivideCodec.Read(reader);
        reader.VerifyEnd();
        Assert.Equal(301, request.Dividend);
        Assert.Equal(3, request.Divisor);
        Assert.Equal((byte)12, request.Precision);

        var (value, remainder) = Math.DivRem(request.Dividend, request.Divisor);
        var writer = new BinaryWriter();
        DivideCodec.ResponseEndOperations.WriteValue(
            new Quotient.WithRemainder(value, remainder),
            writer
        );
        var response = writer.ToArray();
        Assert.Equal([1, 0xc8, 1, 2], response);
        if (folder != null)
            File.WriteAllBytes(Path.Combine(folder, "quotient.bin"), response);
    }

    [Fact]
    public void should_reject_undeclared_precision_flags()
    {
        var reader = new BinaryReader([0xda, 4, 6, 2]);
        var error = Assert.Throws<DecodeException>(() => DivideCodec.Read(reader));
        Assert.Equal("invalid flags", error.Message);
    }
}
