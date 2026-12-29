using System.Text.Json;
using Typeport.Duplex;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.TestSupport.Drivers;
using CalcClient = Typeport.Duplex.TestSupport.Calculator.Client;
using LoginClient = Typeport.Duplex.TestSupport.Login.Client;
using TrackingClient = Typeport.Duplex.TestSupport.Tracking.Client;
using VaultClient = Typeport.Duplex.TestSupport.Vault.Client;

var (secure, untrusted, tlsDir, suite, positional) = ParseArgs(args);
if (positional.Count == 0)
    positional = ["provider", "stdio"];

return positional switch
{
    ["provider", "stdio"] => RunStdioProvider(secure),
    ["provider", "tcp"] => await RunTcpProviderAsync(secure, tlsDir),
    ["provider", "tcp-v2"] => await RunTcpV2ProviderAsync(strict: false),
    ["provider", "tcp-v2-strict"] => await RunTcpV2ProviderAsync(strict: true),
    ["provider", "http", var mode] => await RunHttpProviderAsync(ParseHttpMode(mode), secure),
    ["provider", "ws"] => await RunWsProviderAsync(secure),
    ["client", "stdio", var program, .. var rest] => await RunStdioClientAsync(
        program,
        rest,
        secure,
        untrusted,
        suite
    ),
    ["client", "tcp", var port] => await RunTcpClientAsync(
        int.Parse(port),
        secure,
        untrusted,
        tlsDir,
        suite
    ),
    ["client", "http", var mode, var url] => await RunHttpClientAsync(
        ParseHttpMode(mode),
        new Uri(url),
        secure,
        untrusted,
        suite
    ),
    ["client", "ws", var url] => await RunWsClientAsync(new Uri(url), secure, untrusted, suite),
    _ => throw new ArgumentException($"Unsupported actor arguments: {string.Join(' ', args)}"),
};

static (
    bool Secure,
    bool Untrusted,
    string? TlsDir,
    string Suite,
    List<string> Positional
) ParseArgs(string[] raw)
{
    var secure = false;
    var untrusted = false;
    string? tlsDir = null;
    var suite = "full";
    var positional = new List<string>();
    var i = 0;

    while (i < raw.Length)
    {
        var inStdioChild =
            positional.Count >= 2 && positional[0] == "client" && positional[1] == "stdio";
        if (!inStdioChild)
        {
            if (raw[i] == "--secure")
            {
                secure = true;
                i++;
                continue;
            }
            if (raw[i] == "--untrusted")
            {
                untrusted = true;
                i++;
                continue;
            }
            if (raw[i] == "--tls")
            {
                if (i + 1 >= raw.Length)
                    throw new ArgumentException("--tls requires a directory");
                tlsDir = raw[i + 1];
                i += 2;
                continue;
            }
            if (raw[i] == "--suite")
            {
                if (i + 1 >= raw.Length)
                    throw new ArgumentException("--suite requires a value");
                suite = raw[i + 1];
                i += 2;
                continue;
            }
        }
        positional.Add(raw[i]);
        i++;
    }

    return (secure, untrusted, tlsDir, suite, positional);
}

static HttpMode ParseHttpMode(string value) =>
    value switch
    {
        "long-poll" => HttpMode.LongPoll,
        "events" => HttpMode.Events,
        "stream" => HttpMode.Stream,
        _ => throw new ArgumentException($"Unknown HTTP mode: {value}"),
    };

static void Announce(string value)
{
    Console.WriteLine($"READY {value}");
    Console.Out.Flush();
}

static async Task WaitForStdinEofAsync()
{
    var buffer = new char[64];
    while (await Console.In.ReadAsync(buffer, 0, buffer.Length) > 0) { }
}

static E2eVector LoadVector()
{
    var root = AppContext.BaseDirectory;
    var dir = new DirectoryInfo(root);
    while (dir != null && !File.Exists(Path.Combine(dir.FullName, "tests/duplex/vectors/e2e.json")))
        dir = dir.Parent;
    var path = Path.Combine(
        (dir ?? throw new FileNotFoundException("e2e.json")).FullName,
        "tests/duplex/vectors/e2e.json"
    );
    return JsonSerializer.Deserialize<E2eVector>(
        File.ReadAllText(path),
        new JsonSerializerOptions { PropertyNameCaseInsensitive = true }
    )!;
}

static int RunStdioProvider(bool secure)
{
    var hub = new Hub();
    var thread = hub.Start();
    hub.Post(() =>
    {
        var owner = TestDrivers.PrepareStdioProvider(hub, secure);
        var bundle = TestDrivers.AttachAllProviders(owner.Transport, secure);
        bundle.Calculator.OnClose += _ =>
        {
            owner.Dispose();
            hub.Stop();
        };
        owner.Start();
    });
    return thread.Join(TimeSpan.FromSeconds(30)) ? 0 : 1;
}

static async Task<int> RunTcpProviderAsync(bool secure, string? tlsDir)
{
    var hub = new Hub();
    hub.Start();
    if (tlsDir != null)
    {
        var port = TestTls.ListenFromPem(
            hub,
            tlsDir,
            transport =>
            {
                _ = TestDrivers.AttachAllProviders(transport, false);
                transport.OnShutdown += transport.Disconnect;
            }
        );
        Announce(port.ToString());
        await WaitForStdinEofAsync();
        await hub.StopAsync(() => { });
        return 0;
    }

    using var server = TestDrivers.StartTcpProvider(hub, secure);
    Announce(server.Endpoint.Port.ToString());
    await WaitForStdinEofAsync();
    await hub.StopAsync(() => server.Dispose());
    return 0;
}

static async Task<int> RunTcpV2ProviderAsync(bool strict)
{
    var hub = new Hub();
    hub.Start();
    using var server = TestDrivers.StartTcpV2Provider(hub, strict);
    Announce(server.Endpoint.Port.ToString());
    await WaitForStdinEofAsync();
    await hub.StopAsync(() => server.Dispose());
    return 0;
}

static async Task<int> RunHttpProviderAsync(HttpMode mode, bool secure)
{
    var hub = new Hub();
    hub.Start();
    var (app, provider, url) = await TestDrivers.StartHttpProviderAsync(
        hub,
        mode,
        secure,
        allowOrigin: "*"
    );
    try
    {
        Announce(url.ToString());
        await WaitForStdinEofAsync();
    }
    finally
    {
        provider.Dispose();
        await hub.StopAsync(() => { });
        await app.StopAsync();
        await app.DisposeAsync();
    }
    return 0;
}

static async Task<int> RunWsProviderAsync(bool secure)
{
    var hub = new Hub();
    hub.Start();
    var (app, listener, url) = await TestDrivers.StartWebSocketProviderAsync(hub, secure);
    try
    {
        Announce(url.ToString());
        await WaitForStdinEofAsync();
    }
    finally
    {
        listener.Dispose();
        await hub.StopAsync(() => { });
        await app.StopAsync();
        await app.DisposeAsync();
    }
    return 0;
}

static Task<T> OnHubAsync<T>(Hub hub, Func<T> action)
{
    var tcs = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
    hub.Post(() =>
    {
        try
        {
            tcs.SetResult(action());
        }
        catch (Exception error)
        {
            tcs.SetException(error);
        }
    });
    return tcs.Task;
}

static async Task<int> RunStdioClientAsync(
    string program,
    List<string> arguments,
    bool secure,
    bool untrusted,
    string suite
)
{
    var vector = LoadVector();
    var hub = new Hub();
    hub.Start();
    PreparedTransport? owner = null;
    try
    {
        owner = await OnHubAsync(
            hub,
            () => TestDrivers.PrepareProcessClient(hub, program, arguments, secure, true, untrusted)
        );
        await RunSuiteAsync(hub, owner, suite, secure, vector);
    }
    finally
    {
        await hub.StopAsync(() => owner?.Dispose());
    }
    return 0;
}

static async Task<int> RunTcpClientAsync(
    int port,
    bool secure,
    bool untrusted,
    string? tlsDir,
    string suite
)
{
    var vector = LoadVector();
    var hub = new Hub();
    hub.Start();
    PreparedTransport? owner = null;
    try
    {
        owner =
            tlsDir != null
                ? await TestTls.ConnectFromPemAsync(hub, port, tlsDir)
                : await TestDrivers.ConnectTcpClientAsync(
                    hub,
                    port,
                    secure,
                    true,
                    default,
                    untrusted
                );
        await RunSuiteAsync(hub, owner, suite, secure, vector);
    }
    finally
    {
        await hub.StopAsync(() => owner?.Dispose());
    }
    return 0;
}

static async Task<int> RunHttpClientAsync(
    HttpMode mode,
    Uri url,
    bool secure,
    bool untrusted,
    string suite
)
{
    var vector = LoadVector();
    var hub = new Hub();
    hub.Start();
    PreparedTransport? owner = null;
    try
    {
        owner = await OnHubAsync(
            hub,
            () => TestDrivers.PrepareHttpClient(hub, url, mode, secure, true, untrusted)
        );
        await RunSuiteAsync(hub, owner, suite, secure, vector);
    }
    finally
    {
        await hub.StopAsync(() => owner?.Dispose());
    }
    return 0;
}

static async Task<int> RunWsClientAsync(Uri url, bool secure, bool untrusted, string suite)
{
    var vector = LoadVector();
    var hub = new Hub();
    hub.Start();
    PreparedTransport? owner = null;
    try
    {
        var (connection, prepared) = await TestDrivers.ConnectWebSocketClientAsync(
            hub,
            url,
            secure,
            true,
            default,
            untrusted
        );
        owner = prepared;
        using var _ = connection;
        await RunSuiteAsync(hub, owner, suite, secure, vector);
    }
    finally
    {
        await hub.StopAsync(() => owner?.Dispose());
    }
    return 0;
}

static async Task RunCalculatorWorkloadAsync(
    Hub hub,
    CalcClient.UserChannel calc,
    ConfirmationPolicy policy,
    E2eVector vector,
    CancellationToken token
)
{
    // 1. Unary Add
    var addResult = await (
        await OnHubAsync(
            hub,
            () => calc.AddAsync(new CalcClient.Add(vector.Add.A, vector.Add.B), token)
        )
    );
    if (addResult != vector.Add.Expected)
        throw new Exception($"Add mismatch: got {addResult}, expected {vector.Add.Expected}");

    // 2. Concurrent Divide + reverse Confirm + ByZero + Refusal
    var calls = await OnHubAsync(
        hub,
        () =>
            (
                Success: calc.DivideAsync(
                    new CalcClient.Divide(
                        vector.Divide.Success.Dividend,
                        vector.Divide.Success.Divisor,
                        vector.Divide.Success.Precision
                    ),
                    token
                ),
                ByZero: calc.DivideAsync(
                    new CalcClient.Divide(
                        vector.Divide.ByZero.Dividend,
                        vector.Divide.ByZero.Divisor
                    ),
                    token
                ),
                Refused: calc.DivideAsync(
                    new CalcClient.Divide(
                        vector.Divide.Refused.Dividend,
                        vector.Divide.Refused.Divisor
                    ),
                    token
                )
            )
    );
    var success = await calls.Success;
    var byZero = await calls.ByZero;
    var refused = await calls.Refused;

    if (
        success.IsFailure
        || success.Value is not CalcClient.Quotient.WithRemainder q
        || q.Value != vector.Divide.Success.Value
        || q.Remainder != vector.Divide.Success.Remainder
    )
        throw new Exception($"Divide success mismatch: {success}");
    if (!byZero.IsFailure || byZero.Failure != CalcClient.DivisionFailure.ByZero)
        throw new Exception($"Divide byZero mismatch: {byZero}");
    if (!refused.IsFailure || refused.Failure != CalcClient.DivisionFailure.Refusal)
        throw new Exception($"Divide refused mismatch: {refused}");

    var questions = policy.Observed.OrderBy(x => x, StringComparer.Ordinal).ToArray();
    if (!questions.SequenceEqual(vector.Divide.ExpectedQuestions))
        throw new Exception($"Confirm questions mismatch: [{string.Join(", ", questions)}]");

    // 3. Large fragmented notification
    var largeText = new string('x', vector.LargeNotificationBytes);
    await OnHubAsync(
        hub,
        () =>
        {
            calc.Send(new CalcClient.Log(largeText));
            return true;
        }
    );

    // 4. Download stream exceeding streamWindow (64 > 8)
    using (
        var download = await OnHubAsync(
            hub,
            () => calc.Count(new CalcClient.Count(vector.Count.To), token)
        )
    )
    {
        var phase = await download.Start;
        if (phase != CalcClient.Phase.Active)
            throw new Exception($"Count start mismatch: {phase}");
        var items = new List<uint>();
        while (true)
        {
            var item = await download.ReadAsync();
            if (!item.HasValue)
                break;
            items.Add(item.Value);
        }
        var expectedItems = Enumerable.Range(1, (int)vector.Count.To).Select(i => (uint)i);
        if (!items.SequenceEqual(expectedItems))
            throw new Exception($"Count items mismatch: {items.Count}");
        var countEnd = await download.Result;
        if (countEnd != vector.Count.ExpectedEnd)
            throw new Exception($"Count end mismatch: {countEnd}");
    }

    // 5. Upload stream exceeding streamWindow (40 > 8)
    using (var upload = await OnHubAsync(hub, () => calc.Sum(new CalcClient.Sum(), token)))
    {
        for (long term = 1; term <= vector.Sum.Count; term++)
            await upload.Writer.WriteAsync(term);
        await upload.Writer.FinishAsync();
        var sumEnd = await upload.Result;
        if (sumEnd != vector.Sum.Expected)
            throw new Exception($"Sum mismatch: {sumEnd}");
    }

    // 6. Stream cancellation + recovery
    var cancelDownload = await OnHubAsync(
        hub,
        () => calc.Count(new CalcClient.Count(vector.CancelCount.To), token)
    );
    var cancelPhase = await cancelDownload.Start;
    if (cancelPhase != CalcClient.Phase.Active)
        throw new Exception($"Cancel Count start mismatch: {cancelPhase}");
    for (uint expected = 1; expected <= vector.CancelCount.ReadBeforeCancel; expected++)
    {
        var item = await cancelDownload.ReadAsync();
        if (!item.HasValue || item.Value != expected)
            throw new Exception($"Cancel Count item mismatch: {item}");
    }
    await OnHubAsync(
        hub,
        () =>
        {
            cancelDownload.Dispose();
            return true;
        }
    );

    var postCancel = await (
        await OnHubAsync(
            hub,
            () =>
                calc.AddAsync(
                    new CalcClient.Add(vector.PostCancelAdd.A, vector.PostCancelAdd.B),
                    token
                )
        )
    );
    if (postCancel != vector.PostCancelAdd.Expected)
        throw new Exception($"Post-cancel Add mismatch: {postCancel}");
}

static async Task RunSuiteAsync(
    Hub hub,
    PreparedTransport owner,
    string suite,
    bool secure,
    E2eVector vector
)
{
    using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(15));
    var token = cts.Token;

    if (suite is "login-wrong-token" or "login-unknown-user")
    {
        var (loginUser, loginToken, expectedDenial) =
            suite == "login-wrong-token"
                ? (vector.Login.ValidUser, vector.Login.WrongToken, LoginClient.Denial.WrongToken)
                : (
                    vector.Login.UnknownUser,
                    vector.Login.ValidToken,
                    LoginClient.Denial.UnknownUser
                );
        var closed = new TaskCompletionSource<ErrorCode>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        var login = await OnHubAsync(
            hub,
            () =>
            {
                var channel = new LoginClient.MemberChannel(
                    owner.Transport,
                    new LoginClient.Credentials(loginUser, loginToken),
                    new ChannelOptions { StreamWindow = 8 }
                );
                channel.OnClose += closeReason => closed.TrySetResult(closeReason);
                owner.Start();
                return channel;
            }
        );

        var reason = await closed.Task.WaitAsync(token);
        if (reason != ErrorCode.Denial)
            throw new Exception($"Expected Denial close reason, got {reason}");
        if (login.Denial != expectedDenial)
            throw new Exception($"Expected refusal {expectedDenial}, got {login.Denial}");
        return;
    }

    if (suite == "v2-migration")
    {
        var (calcV2, policyV2) = await OnHubAsync(
            hub,
            () =>
            {
                var confirmation = new ConfirmationPolicy(vector.ApprovedPrefix);
                var channel = TestDrivers.AttachCalculatorClient(owner.Transport, confirmation);
                owner.Start();
                return (channel, confirmation);
            }
        );
        await RunCalculatorWorkloadAsync(hub, calcV2, policyV2, vector, token);
        await OnHubAsync(
            hub,
            () =>
            {
                calcV2.Close();
                return true;
            }
        );
        return;
    }

    if (suite == "version-refusal")
    {
        var closed = new TaskCompletionSource<ErrorCode>(
            TaskCreationOptions.RunContinuationsAsynchronously
        );
        var calcRefused = await OnHubAsync(
            hub,
            () =>
            {
                var channel = TestDrivers.AttachCalculatorClient(
                    owner.Transport,
                    new ConfirmationPolicy()
                );
                channel.OnClose += closeReason => closed.TrySetResult(closeReason);
                owner.Start();
                return channel;
            }
        );
        var reason = await closed.Task.WaitAsync(token);
        if (reason != ErrorCode.VersionMismatch)
            throw new Exception($"Expected VersionMismatch, got {reason}");
        if (calcRefused.VersionRefusal == null)
            throw new Exception("Expected VersionRefusal detail");
        return;
    }

    if (suite == "untrusted-key")
    {
        var user = await OnHubAsync(
            hub,
            () =>
            {
                var channel = TestDrivers.AttachCalculatorClient(
                    owner.Transport,
                    new ConfirmationPolicy()
                );
                owner.Start();
                return channel;
            }
        );

        try
        {
            await (await OnHubAsync(hub, () => user.AddAsync(new CalcClient.Add(1, 2), token)));
            throw new Exception("Untrusted Noise client unexpectedly succeeded");
        }
        catch (ChannelException ex) when (ex.Code is ErrorCode.Insecure or ErrorCode.ConnectionLoss)
        {
            return;
        }
    }

    if (suite != "full")
        throw new ArgumentException($"Unknown suite: {suite}");

    var (calc, policy, loginChannel, tracking, vault) = await OnHubAsync(
        hub,
        () =>
        {
            var opts = new ChannelOptions { StreamWindow = 8 };
            var confirmation = new ConfirmationPolicy(vector.ApprovedPrefix);
            var calculatorChannel = TestDrivers.AttachCalculatorClient(
                owner.Transport,
                confirmation,
                opts
            );
            var member = new LoginClient.MemberChannel(
                owner.Transport,
                new LoginClient.Credentials(vector.Login.ValidUser, vector.Login.ValidToken),
                opts
            );
            var observer = new TrackingClient.ObserverChannel(
                owner.Transport,
                new TrackingClient.ObserverRouter(),
                opts
            );
            var asker = new VaultClient.AskerChannel(owner.Transport, opts);
            owner.Start();
            return (calculatorChannel, confirmation, member, observer, asker);
        }
    );

    await RunCalculatorWorkloadAsync(hub, calc, policy, vector, token);

    // 7. Multiplexed Login handshake ack + Whoami
    var whoami = await (
        await OnHubAsync(hub, () => loginChannel.WhoamiAsync(new LoginClient.Whoami(), token))
    );
    if (whoami != vector.Login.ValidUser)
        throw new Exception($"Whoami mismatch: {whoami}");
    if (loginChannel.Ack?.Greeting != vector.Login.ExpectedGreeting)
        throw new Exception($"Login Ack mismatch: {loginChannel.Ack?.Greeting}");

    // 8. Multiplexed Tracking snapshots + Event + Echo
    await OnHubAsync(
        hub,
        () =>
        {
            foreach (var pos in vector.Tracking.Positions)
                tracking.Send(new TrackingClient.Position(pos.EntityId, pos.Text));
            tracking.Send(new TrackingClient.Event(vector.Tracking.EventText));
            return true;
        }
    );
    var echoed = await (
        await OnHubAsync(
            hub,
            () => tracking.EchoAsync(new TrackingClient.Echo(vector.Tracking.EchoValue), token)
        )
    );
    if (echoed != vector.Tracking.EchoValue)
        throw new Exception($"Echo mismatch: {echoed}");

    // 9. Multiplexed Vault security enforcement
    if (secure)
    {
        var secret = await (
            await OnHubAsync(
                hub,
                () => vault.RevealAsync(new VaultClient.Reveal(vector.Vault.SecretName), token)
            )
        );
        if (secret != vector.Vault.ExpectedSecret)
            throw new Exception($"Vault secret mismatch: {secret}");
    }
    else
    {
        try
        {
            await (
                await OnHubAsync(
                    hub,
                    () => vault.RevealAsync(new VaultClient.Reveal(vector.Vault.SecretName), token)
                )
            );
            throw new Exception("Vault unexpectedly succeeded on cleartext transport");
        }
        catch (ChannelException ex) when (ex.Code == ErrorCode.Insecure) { }
    }

    await OnHubAsync(
        hub,
        () =>
        {
            calc.Close();
            loginChannel.Close();
            tracking.Close();
            vault.Close();
            return true;
        }
    );
}

sealed record E2eVector(
    AddCase Add,
    AddCase PostCancelAdd,
    string ApprovedPrefix,
    DivideCases Divide,
    int LargeNotificationBytes,
    CountCase Count,
    CancelCountCase CancelCount,
    SumCase Sum,
    LoginCase Login,
    VaultCase Vault,
    TrackingCase Tracking
);

sealed record AddCase(long A, long B, long Expected);

sealed record DivideCases(
    DivideSuccess Success,
    DivideInput ByZero,
    DivideInput Refused,
    string[] ExpectedQuestions
);

sealed record DivideSuccess(
    long Dividend,
    long Divisor,
    byte Precision,
    long Value,
    long Remainder
);

sealed record DivideInput(long Dividend, long Divisor);

sealed record CountCase(uint To, ulong ExpectedEnd);

sealed record CancelCountCase(uint To, int ReadBeforeCancel);

sealed record SumCase(long Count, long Expected);

sealed record LoginCase(
    string ValidUser,
    string ValidToken,
    string ExpectedGreeting,
    string WrongToken,
    string UnknownUser
);

sealed record VaultCase(string SecretName, string ExpectedSecret);

sealed record TrackingCase(uint EchoValue, PositionCase[] Positions, string EventText);

sealed record PositionCase(uint EntityId, string Text);
