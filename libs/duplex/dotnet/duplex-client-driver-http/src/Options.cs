#nullable enable
using System;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Client.Driver.Http;

public sealed class ClientHttpOptions
{
    public ClientHttpOptions(
        Uri address,
        HttpMode mode,
        int maxPostBytes = Records.DefaultLimit,
        int maxRecordBytes = Records.DefaultLimit,
        int maxQueuedBytes = Records.DefaultLimit
    )
    {
        if (
            address == null
            || !address.IsAbsoluteUri
            || (address.Scheme != Uri.UriSchemeHttp && address.Scheme != Uri.UriSchemeHttps)
            || address.UserInfo.Length != 0
            || address.Fragment.Length != 0
        )
            throw new ArgumentException(
                "Expected an absolute HTTP(S) URL without credentials or fragment",
                nameof(address)
            );
        if (maxPostBytes <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxPostBytes));
        if (maxRecordBytes <= 0 || maxRecordBytes > Records.MaxLength)
            throw new ArgumentOutOfRangeException(nameof(maxRecordBytes));
        if (maxQueuedBytes <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxQueuedBytes));
        Mode = mode ?? throw new ArgumentNullException(nameof(mode));
        Address = address;
        Downstream = new UriBuilder(address) { Path = mode.GetPath(address.AbsolutePath) }.Uri;
        MaxPostBytes = maxPostBytes;
        MaxRecordBytes = maxRecordBytes;
        MaxQueuedBytes = maxQueuedBytes;
    }

    public Uri Address { get; }
    public Uri Downstream { get; }
    public HttpMode Mode { get; }
    public int MaxPostBytes { get; }
    public int MaxRecordBytes { get; }
    public int MaxQueuedBytes { get; }
}
