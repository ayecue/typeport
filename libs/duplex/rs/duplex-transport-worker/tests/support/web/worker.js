import { receiveMessageOnPort } from "node:worker_threads";

// Stands in for the global scope of a worker, which Node's main thread doesn't have.
export class WorkerGlobal {
    static #target = new EventTarget();

    static install() {
        for (const name of ["addEventListener", "removeEventListener"])
            globalThis[name] = (...args) => WorkerGlobal.#target[name](...args);
    }

    static dispatch(data, ports) {
        WorkerGlobal.#target.dispatchEvent(new MessageEvent("message", { data, ports }));
    }

    static readMessage(port) {
        return receiveMessageOnPort(port)?.message;
    }
}

export class WorkerStub extends EventTarget {
    static create(mode) {
        const worker = new WorkerStub();

        worker.mode = mode;
        worker.received = [];
        worker.listeners = 0;

        return worker;
    }

    addEventListener(name, listener) {
        super.addEventListener(name, listener);
        this.listeners++;
    }

    removeEventListener(name, listener) {
        super.removeEventListener(name, listener);
        this.listeners--;
    }

    postMessage(message, transfer) {
        if (this.mode === "throw") throw new Error("transfer");

        const { data, ports } = structuredClone({ data: message, ports: transfer }, { transfer });

        this.received.push({ data, ports });
        if (this.mode === "error") this.fail();
        if (this.mode === "deliver") WorkerGlobal.dispatch(data, ports);
    }

    fail() {
        this.dispatchEvent(new Event("error"));
    }

    getChannels(index) {
        return this.received[index].data;
    }

    getPorts(index) {
        return this.received[index].ports;
    }
}
