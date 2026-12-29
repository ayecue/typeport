using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Security;

namespace Typeport.Duplex.Bench;

/// <summary>Noise XX handshake, ChaCha20-Poly1305 session, and Ed25519 signed-batch benchmarks.</summary>
[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class SecurityBenchmarks
{
    private static readonly byte[] ClientSecret = Enumerable
        .Range(0, 32)
        .Select(index => (byte)(index + 1))
        .ToArray();
    private static readonly byte[] ServerSecret = Enumerable
        .Range(0, 32)
        .Select(index => (byte)(index + 65))
        .ToArray();

    private NoiseSecurity authClient = null!;
    private NoiseSecurity authServer = null!;
    private NoiseSecurity signedClient = null!;
    private NoiseSecurity signedServer = null!;
    private ISecureSession authSender = null!;
    private ISecureSession authReceiver = null!;
    private ISecureSession signedSender = null!;
    private ISecureSession signedReceiver = null!;
    private byte[] batch = [];

    [Params(32, 1024, 65536)]
    public int BatchBytes { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        var clientPublic = NoiseSecurity.DerivePublicKey(ClientSecret);
        var serverPublic = NoiseSecurity.DerivePublicKey(ServerSecret);
        authClient = new NoiseSecurity(
            SecurityRole.Initiator,
            ClientSecret,
            NoiseSecurity.CreatePinnedKeyVerifier(serverPublic),
            signsBatches: false
        );
        authServer = new NoiseSecurity(
            SecurityRole.Responder,
            ServerSecret,
            NoiseSecurity.CreatePinnedKeyVerifier(clientPublic),
            signsBatches: false
        );
        signedClient = new NoiseSecurity(
            SecurityRole.Initiator,
            ClientSecret,
            NoiseSecurity.CreatePinnedKeyVerifier(serverPublic),
            signsBatches: true
        );
        signedServer = new NoiseSecurity(
            SecurityRole.Responder,
            ServerSecret,
            NoiseSecurity.CreatePinnedKeyVerifier(clientPublic),
            signsBatches: true
        );
        (authSender, authReceiver) = CompleteHandshake(authClient, authServer);
        (signedSender, signedReceiver) = CompleteHandshake(signedClient, signedServer);

        batch = new byte[BatchBytes + 2];
        batch[0] = BatchWriter.CoreMajor;
        batch[1] = 1;
        for (var index = 2; index < batch.Length; index++)
        {
            batch[index] = (byte)(index & 0xff);
        }
    }

    [Benchmark]
    public bool NoiseHandshake()
    {
        var (initiator, responder) = CompleteHandshake(authClient, authServer);
        return initiator.IsReady && responder.IsReady;
    }

    [Benchmark]
    public int AuthenticatedSession()
    {
        var sealedBatch = authSender.Seal(batch);
        if (!authReceiver.TryReceive(sealedBatch, out var opened, out _) || opened == null)
        {
            throw new InvalidOperationException("failed to unseal batch");
        }
        return opened.Length;
    }

    [Benchmark]
    public int SignedBatches()
    {
        var sealedBatch = signedSender.Seal(batch);
        if (!signedReceiver.TryReceive(sealedBatch, out var opened, out _) || opened == null)
        {
            throw new InvalidOperationException("failed to unseal signed batch");
        }
        return opened.Length;
    }

    private static (ISecureSession Initiator, ISecureSession Responder) CompleteHandshake(
        NoiseSecurity initiatorSecurity,
        NoiseSecurity responderSecurity
    )
    {
        var initiator = initiatorSecurity.CreateSession(BatchWriter.CoreMajor);
        var responder = responderSecurity.CreateSession(BatchWriter.CoreMajor);
        var msg1 = initiator.StartHandshake()!;
        if (!responder.TryReceive(msg1, out _, out var msg2) || msg2 == null)
            throw new InvalidOperationException("handshake step 1 failed");
        if (!initiator.TryReceive(msg2, out _, out var msg3) || msg3 == null)
            throw new InvalidOperationException("handshake step 2 failed");
        if (!responder.TryReceive(msg3, out _, out _))
            throw new InvalidOperationException("handshake step 3 failed");
        return (initiator, responder);
    }
}
