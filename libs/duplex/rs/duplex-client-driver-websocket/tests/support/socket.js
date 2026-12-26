export class MockSocket {
    static reportFailure(message) {
        console.error(message);
    }

    static create(initialState) {
        const socket = {
            readyState: initialState,
            bufferedAmount: 0,
            binaryType: "blob",
            onopen: null,
            onmessage: null,
            onclose: null,
            onerror: null,
            sent: [],
            closedCode: null,
            failSend: false,
            send(data) {
                if (this.failSend) throw new Error("send failed");
                this.sent.push(new Uint8Array(data));
            },
            close(code) {
                this.closedCode = code;
                this.readyState = 3;
            },
            open() {
                this.readyState = 1;
                this.onopen?.(new Event("open"));
            },
            deliverBinary(bytes) {
                const copy = new Uint8Array(bytes);
                this.onmessage?.(new MessageEvent("message", { data: copy.buffer }));
            },
            deliverText(text) {
                this.onmessage?.(new MessageEvent("message", { data: text }));
            },
            closeClean() {
                this.readyState = 3;
                this.onclose?.({ wasClean: true });
            },
            closeUnclean() {
                this.readyState = 3;
                this.onclose?.({ wasClean: false });
            },
            triggerError() {
                this.onerror?.(new Event("error"));
            },
            setBufferedAmount(value) {
                this.bufferedAmount = value;
            },
            setFailSend(value) {
                this.failSend = value;
            },
            hasListeners() {
                return Boolean(this.onopen || this.onmessage || this.onclose || this.onerror);
            },
            sentCount() {
                return this.sent.length;
            },
            closedCodeValue() {
                return this.closedCode === null ? -1 : this.closedCode;
            },
            binaryTypeValue() {
                return this.binaryType;
            },
        };
        return socket;
    }

    static installGlobalConstructor() {
        const created = [];
        globalThis.WebSocket = function MockGlobalWebSocket(url) {
            const socket = MockSocket.create(0);
            socket.url = url;
            created.push(socket);
            return socket;
        };
        globalThis.WebSocket.CONNECTING = 0;
        globalThis.WebSocket.OPEN = 1;
        globalThis.WebSocket.CLOSING = 2;
        globalThis.WebSocket.CLOSED = 3;
        MockSocket.createdSockets = created;
    }

    static createdCount() {
        return MockSocket.createdSockets ? MockSocket.createdSockets.length : 0;
    }

    static lastCreated() {
        return MockSocket.createdSockets[MockSocket.createdSockets.length - 1];
    }
}
