#nullable enable
using System;
using System.Net;
using System.Net.Sockets;
using System.Threading;

namespace Typeport.Duplex.Driver.Stream;

public sealed class TcpProvider : IDisposable
{
    private readonly TcpListener listener;
    private readonly Hub hub;
    private readonly Action<StreamDriver> accept;
    private readonly ITransportSecurity? security;
    private Thread? acceptor;
    private volatile bool stopSignal;

    public TcpProvider(
        Hub hub,
        IPEndPoint endpoint,
        Action<StreamDriver> accept,
        ITransportSecurity? security = null
    )
    {
        this.hub = hub;
        this.accept = accept;
        this.security = security;
        listener = new TcpListener(endpoint);
    }

    public IPEndPoint Endpoint => (IPEndPoint)listener.LocalEndpoint;

    public void Start()
    {
        listener.Start();
        acceptor = new Thread(Accept) { IsBackground = true, Name = "duplex tcp acceptor" };
        acceptor.Start();
    }

    private void Accept()
    {
        while (!stopSignal)
        {
            TcpClient client;
            try
            {
                client = listener.AcceptTcpClient();
            }
            catch (Exception error)
                when (error is SocketException
                    || error is ObjectDisposedException
                    || error is InvalidOperationException
                )
            {
                return;
            }
            var driver = StreamDriver.CreateFromTcpClient(hub, client, security);
            hub.Post(() =>
            {
                accept(driver);
                driver.Start();
            });
        }
    }

    public void Dispose()
    {
        stopSignal = true;
        listener.Stop();
    }
}
