import { getEventListeners } from "node:events";

export class Port {
    static reportFailure(message) {
        console.error(message);
    }

    static create(replay, data, failure) {
        const { port1: port, port2 } = new MessageChannel();
        if (replay === "linked") {
            port.peer = Port.prepare(port2);
            port.peer.peer = port;
        }
        return Port.prepare(port, replay, data, failure);
    }

    static prepare(port, replay, data, failure) {
        const steps = [];
        const record = (step) => {
            steps.push(step);
            if (step === failure) throw new Error(step);
        };
        const add = port.addEventListener.bind(port);
        port.addEventListener = (name, listener) => {
            // Some targets replay their state before storing the new listener.
            if (name === replay) listener(new MessageEvent(name, { data }));
            add(name, listener);
            record(name);
        };
        port.receive = (value) => port.dispatchEvent(new MessageEvent("message", { data: value }));
        port.start = () => {
            if (replay === "start") {
                if (data === undefined) port.dispatchEvent(new Event("close"));
                else port.receive(data);
            }
            record("start");
        };
        port.postMessage = (value, transfer) => {
            if (value instanceof Uint8Array) {
                port.batch = structuredClone(value, { transfer });
                if (replay === "post" && data !== undefined) port.receive(data);
                record("post");
                port.peer?.receive(port.batch);
            } else {
                record(Array.isArray(value) ? value[0] : value);
                port.peer?.receive(value);
                if (value === "duplex:received") {
                    if (port.duplicateReceipts) port.peer.receive(value);
                    if (port.ackResponse === "close") port.dispatchEvent(new Event("close"));
                    else if (port.ackResponse) port.receive(port.ackResponse);
                }
            }
        };
        const close = port.close.bind(port);
        port.isClosed = false;
        port.close = () => {
            port.isClosed = true;
            close();
        };
        port.getSteps = () => steps.join(" ");
        port.hasListeners = () =>
            ["message", "close"].some((name) => getEventListeners(port, name).length);
        return port;
    }
}
