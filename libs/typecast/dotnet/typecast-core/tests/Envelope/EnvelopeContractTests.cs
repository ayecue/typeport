using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Core.Tests.Envelope;

public sealed class EnvelopeContractTests
{
    [Fact]
    public void should_extend_envelope_with_resumable_interface()
    {
        Assert.True(typeof(IEnvelope).IsInterface);
        Assert.True(typeof(IResumableEnvelope).IsInterface);
        Assert.True(typeof(IEnvelope).IsAssignableFrom(typeof(IResumableEnvelope)));

        var contracts = Assert.Single(typeof(IResumableEnvelope).GetInterfaces());
        Assert.Equal(typeof(IEnvelope), contracts);
    }

    [Fact]
    public void should_declare_envelope_member_signatures()
    {
        Assert.Equal(typeof(int), typeof(IEnvelope).GetProperty("MaxHeaderBytes")!.PropertyType);
        Assert.Equal(typeof(int), typeof(IEnvelope).GetProperty("MaxRecordBytes")!.PropertyType);
        Assert.Equal(typeof(byte[]), typeof(IEnvelope).GetProperty("Footer")!.PropertyType);

        var createHeader = typeof(IEnvelope).GetMethod("CreateHeader");
        Assert.NotNull(createHeader);
        Assert.Equal(typeof(byte[]), createHeader.ReturnType);
        Assert.Equal(
            new[] { typeof(int) },
            createHeader.GetParameters().Select(p => p.ParameterType)
        );

        var findRecord = typeof(IEnvelope).GetMethod("FindRecord");
        Assert.NotNull(findRecord);
        Assert.Equal(typeof(RecordSpan?), findRecord.ReturnType);
        Assert.Equal(
            new[] { typeof(byte[]), typeof(int), typeof(int), typeof(int) },
            findRecord.GetParameters().Select(p => p.ParameterType)
        );

        var resumeRecord = typeof(IResumableEnvelope).GetMethod("ResumeRecord");
        Assert.NotNull(resumeRecord);
        Assert.Equal(typeof(RecordSpan?), resumeRecord.ReturnType);
        Assert.Equal(
            new[] { typeof(byte[]), typeof(int), typeof(int), typeof(int), typeof(int) },
            resumeRecord.GetParameters().Select(p => p.ParameterType)
        );
    }
}
