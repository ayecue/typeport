using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.Internal.Frames;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Duplex.Bench.Clients;

internal sealed class Connection : IAsyncDisposable
{
    private readonly TcpClient client = new() { NoDelay = true };
    private readonly ClientFrameCodec frames = new();
    private readonly RecordStream batches = new(LengthEnvelope.Instance);
    private readonly Queue<byte[]> receivedQueue = new();
    private readonly byte[] buffer = new byte[64 * 1024];
    private readonly ISecureSession? session = ClientNoise
        .CreateClient()
        ?.CreateSession(BatchWriter.CoreMajor);
    private System.IO.Stream stream = System.IO.Stream.Null;
    private uint connection;
    private byte[] request = [];

    public async Task OpenAsync(int port, CancellationToken token)
    {
        await client.ConnectAsync(IPAddress.Loopback, port, token);
        // ClientTls authenticates synchronously, so interrupt it by closing the socket.
        using var registration = token.Register(client.Dispose);
        stream = ClientTls.Connect(client.GetStream());
        if (session != null)
        {
            await WriteAsync(session.StartHandshake()!, token);
            if (
                !session.TryReceive(await ReceiveRecordAsync(token), out _, out var reply)
                || reply == null
            )
                throw new InvalidDataException("The server did not complete the Noise handshake.");
            await WriteAsync(reply, token);
        }
        frames.ValidateListen(await ReceiveAsync(token));
        await SendAsync(ClientFrameCodec.EncodeOpen(), token);
        connection = frames.ReadConnection(await ReceiveAsync(token));
        request = EncodeLog("a short log line");
    }

    public async Task ExchangeAsync(CancellationToken token)
    {
        await SendAsync(request, token);
        await ReceiveProgressAsync(token);
    }

    public byte[] EncodeLog(string text) => ClientFrameCodec.EncodeLogs(connection, text, 1);

    public byte[][] EncodeLogFragments(string text) =>
        ClientFrameCodec.EncodeFragments(connection, text);

    public ValueTask SendAsync(byte[] batch, CancellationToken token) =>
        WriteAsync(session == null ? batch : session.Seal(batch), token);

    public async Task ReceiveProgressAsync(CancellationToken token) =>
        frames.ValidateProgress(await ReceiveAsync(token), connection);

    private async ValueTask<byte[]> ReceiveAsync(CancellationToken token)
    {
        var recordBytes = await ReceiveRecordAsync(token);
        if (session == null)
        {
            return recordBytes;
        }
        return session.TryReceive(recordBytes, out var batch, out _) && batch != null
            ? batch
            : throw new InvalidDataException("the server sent a batch that isn't authentic");
    }

    private ValueTask WriteAsync(byte[] batch, CancellationToken token)
    {
        var header = LengthEnvelope.Instance.CreateHeader(batch.Length);
        var record = new byte[header.Length + batch.Length];
        header.CopyTo(record, 0);
        batch.CopyTo(record, header.Length);
        return stream.WriteAsync(record, token);
    }

    private async ValueTask<byte[]> ReceiveRecordAsync(CancellationToken token)
    {
        while (receivedQueue.Count == 0)
        {
            var count = await stream.ReadAsync(buffer, token);
            if (count == 0)
            {
                throw new EndOfStreamException();
            }
            batches.Process(buffer, count, receivedQueue.Enqueue);
        }
        if (receivedQueue.Count != 1 || batches.UnreadBytes != 0)
            throw new InvalidDataException("Received unsolicited data after the calculator reply.");
        return receivedQueue.Dequeue();
    }

    public async ValueTask DisposeAsync()
    {
        try
        {
            await stream.DisposeAsync();
        }
        finally
        {
            client.Dispose();
        }
    }
}
