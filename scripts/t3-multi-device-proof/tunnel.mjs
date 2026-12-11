import { randomBytes } from "node:crypto";
import { createServer } from "node:net";
import { openSocket, socketUrl, ticket } from "./t3-client.mjs";

const proofLimit = 8192;
const readLimit = 10000;
const greeting = Buffer.from([0, 255, 84, 51]);

async function acceptsRpcTicket(origin, wsTicket) {
  try {
    const socket = await openSocket(socketUrl(origin, "/ws", wsTicket));
    socket.close();
    return true;
  } catch { return false; }
}

export async function listen(origin, log, { echoOnly = false } = {}) {
  const sockets = new Set();
  const server = createServer((socket) => {
    sockets.add(socket);
    socket.on("error", () => socket.destroy());
    socket.on("close", () => sockets.delete(socket));
    if (echoOnly) {
      socket.pipe(socket);
      return;
    }
    let input = Buffer.alloc(0);
    function collect(chunk) {
      input = Buffer.concat([input, chunk]);
      const end = input.indexOf(10);
      if (input.length > proofLimit) return refuseFrame();
      if (end < 0) return;
      socket.pause();
      socket.off("data", collect);
      void verify(input.subarray(0, end).toString("latin1"), input.length === end + 1);
    }
    function refuseFrame() {
      log({ validAccepted: false, failurePhase: "frame" });
      socket.destroy();
    }
    async function verify(wsTicket, framed) {
      if (!framed || !/^[a-zA-Z0-9._~-]+$/.test(wsTicket)) return refuseFrame();
      const validAccepted = await acceptsRpcTicket(origin, wsTicket);
      log(validAccepted ? { validAccepted } : { validAccepted, failurePhase: "upgrade" });
      if (!validAccepted || socket.destroyed) return socket.destroy();
      socket.setTimeout(0);
      socket.write(greeting);
      socket.pipe(socket);
      socket.resume();
    }
    socket.setTimeout(readLimit, () => socket.destroy());
    socket.on("data", collect);
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  return {
    port: server.address().port,
    close() {
      for (const socket of sockets) socket.destroy();
      server.close();
    },
  };
}

export async function probeTunnel(origin, token, port, { idle, hold, log, echoOnly = false }) {
  const proof = echoOnly ? null : await ticket(origin, token, "rpc");
  const media = await ticket(origin, token, "media");
  let pending;
  let socketClosed = false;
  let idleStarted;
  const socket = await openSocket(socketUrl(origin, "/api/preview/tunnel", media, port), (event) => {
    if (!pending) return;
    if (typeof event.data === "string") return pending.fail(new Error("Tunnel returned a text frame"));
    pending.data = Buffer.concat([pending.data, Buffer.from(event.data)]);
    if (pending.data.length < pending.expected.length) return;
    if (pending.data.equals(pending.expected)) pending.done();
    else pending.fail(new Error("Unexpected tunnel bytes"));
  });
  function check(expected, send) {
    if (socketClosed || socket.readyState !== WebSocket.OPEN) {
      throw new Error("Tunnel closed before binary round-trip");
    }
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => pending.fail(new Error("Tunnel read timed out")), readLimit);
      const finish = (error) => {
        clearTimeout(timer);
        pending = undefined;
        if (error) reject(error);
        else resolve();
      };
      pending = { expected, data: Buffer.alloc(0), fail: finish, done: () => finish() };
      socket.send(send);
    });
  }
  const closed = new Promise((resolve) => {
    socket.addEventListener("close", ({ code }) => {
      socketClosed = true;
      const now = performance.now();
      log({
        closedAfterSeconds: (now - started) / 1000,
        closeCode: code,
        ...(idleStarted === undefined ? {} : { idleElapsedSeconds: (now - idleStarted) / 1000 }),
      });
      pending?.fail(new Error("Tunnel closed during binary read"));
      resolve();
    }, { once: true });
  });
  const started = performance.now();
  try {
    if (proof) await check(greeting, Buffer.from(proof + "\n"));
    await roundTrip("initial");
    if (idle) {
      idleStarted = performance.now();
      log({ idleSeconds: idle });
      await sleepOrClose(idle * 1000, closed);
      await roundTrip("after idle");
      idleStarted = undefined;
    }
    if (hold) {
      log({ holdSeconds: hold });
      const deadline = performance.now() + hold * 1000;
      while (performance.now() < deadline) {
        await sleepOrClose(Math.min(15000, deadline - performance.now()), closed);
        await roundTrip("during hold");
      }
    }
  } finally {
    if (!socketClosed) socket.close();
  }
  async function roundTrip(phase) {
    const bytes = randomBytes(64);
    await check(bytes, bytes);
    log({ phase, binaryRoundTripBytes: bytes.length });
  }
}

async function sleepOrClose(ms, closed) {
  let timer;
  try {
    await Promise.race([new Promise((resolve) => { timer = setTimeout(resolve, ms); }), closed]);
  } finally { clearTimeout(timer); }
}
