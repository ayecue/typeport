---
rs/duplex-core: none
rs/duplex-transport: none
rs/duplex-tokio: none
rs/duplex-provider-tokio: none
rs/duplex-client-driver-http: none
rs/duplex-provider-driver-http: none
rs/duplex-transport-http: none
rs/duplex-client-driver-stream: none
rs/duplex-provider-driver-stream: none
rs/duplex-transport-stream: none
rs/duplex-client-driver-websocket: none
rs/duplex-provider-driver-websocket: none
rs/duplex-transport-websocket: none
rs/duplex-client-driver-worker: none
rs/duplex-provider-driver-worker: none
rs/duplex-transport-worker: none
ts/@typeport/duplex-core: none
ts/@typeport/duplex-transport: none
ts/@typeport/duplex-client-driver-http: none
ts/@typeport/duplex-provider-driver-http: none
ts/@typeport/duplex-transport-http: none
ts/@typeport/duplex-client-driver-stream: none
ts/@typeport/duplex-provider-driver-stream: none
ts/@typeport/duplex-transport-stream: none
ts/@typeport/duplex-client-driver-websocket: none
ts/@typeport/duplex-provider-driver-websocket: none
ts/@typeport/duplex-transport-websocket: none
ts/@typeport/duplex-client-driver-worker: none
ts/@typeport/duplex-provider-driver-worker: none
ts/@typeport/duplex-transport-worker: none
dotnet/Typeport.Duplex.Core: none
dotnet/Typeport.Duplex.Core.Sources: none
dotnet/Typeport.Duplex.Transport: none
dotnet/Typeport.Duplex.Transport.Sources: none
dotnet/Typeport.Duplex.Client.Driver.Http: none
dotnet/Typeport.Duplex.Client.Driver.Http.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.Http: none
dotnet/Typeport.Duplex.Provider.Driver.Http.Sources: none
dotnet/Typeport.Duplex.Transport.Http: none
dotnet/Typeport.Duplex.Transport.Http.Sources: none
dotnet/Typeport.Duplex.Client.Driver.Stream: none
dotnet/Typeport.Duplex.Client.Driver.Stream.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.Stream: none
dotnet/Typeport.Duplex.Provider.Driver.Stream.Sources: none
dotnet/Typeport.Duplex.Transport.Stream: none
dotnet/Typeport.Duplex.Transport.Stream.Sources: none
dotnet/Typeport.Duplex.Client.Driver.WebSocket: none
dotnet/Typeport.Duplex.Client.Driver.WebSocket.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.WebSocket: none
dotnet/Typeport.Duplex.Provider.Driver.WebSocket.Sources: none
dotnet/Typeport.Duplex.Transport.WebSocket: none
dotnet/Typeport.Duplex.Transport.WebSocket.Sources: none
dotnet/Typeport.Duplex.Client.Driver.Worker: none
dotnet/Typeport.Duplex.Client.Driver.Worker.Sources: none
dotnet/Typeport.Duplex.Provider.Driver.Worker: none
dotnet/Typeport.Duplex.Provider.Driver.Worker.Sources: none
dotnet/Typeport.Duplex.Transport.Worker: none
dotnet/Typeport.Duplex.Transport.Worker.Sources: none
---

Choose the client or provider driver for HTTP, streams, WebSockets or workers. Prepare the transport, attach the channels, then start it once. In .NET, replace `TcpProvider` with `TcpServer` and include `PathBase` in the configured HTTP route.

Custom drivers submit records with a sequence number. Complete each pending write once or report a disconnect. Only failed writes count toward submission failures. Report clean EOF separately so the transport can dispatch complete messages that precede a peer close.

HTTP clients reopen SSE and binary GETs only after the receive cursor advances. Empty long polls continue. Interrupted POSTs are never replayed. Rust providers can end a GET to receive acknowledgements while a POST waits.
