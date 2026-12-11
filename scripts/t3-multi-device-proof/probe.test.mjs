import { expect, test } from "bun:test";
import { createConnection } from "node:net";
import { descriptorPath, exchange, openSocket, pair, request, socketUrl } from "./t3-client.mjs";
import { listen, probeTunnel } from "./tunnel.mjs";

function fakeT3(id, {
  wrongIdentity = false, unsupported = false, terminal = true, refuseRpc = false, closeAfterEcho = false,
} = {}) {
  const redeem = new Map([["local-pairing", "access:write access:read terminal:operate"]]);
  const sessions = new Map();
  const tickets = new Map();
  const upgrades = new Set();
  const sockets = new Map();
  const exchanges = [];
  const issuedTicketUses = [];
  let rpcChecks = 0;
  let tunnelOutputBytes = 0;
  let peer;
  let listenerPort;
  const server = Bun.serve({
    hostname: "127.0.0.1", port: 0,
    async fetch(req, server) {
      const url = new URL(req.url);
      const bearer = req.headers.get("authorization")?.replace(/^Bearer /, "");
      if (url.pathname === descriptorPath) {
        return Response.json({
          environmentId: wrongIdentity ? "other" : id,
          serverVersion: "fake", orchestrationProtocolVersion: 2,
        });
      }
      if (url.pathname === "/oauth/token") {
        const form = await req.formData();
        exchanges.push(form.get("subject_token"));
        const credential = form.get("subject_token");
        const grant = redeem.get(credential);
        if (!redeem.delete(credential)) return new Response(null, { status: 401 });
        const requested = form.get("scope")?.split(" ") ?? grant.split(" ");
        const scope = requested.filter((entry) =>
          grant.split(" ").includes(entry) && (terminal || entry !== "terminal:operate")
        ).join(" ");
        const access_token = crypto.randomUUID();
        sessions.set(access_token, scope);
        return Response.json({ token_type: "Bearer", scope, access_token });
      }
      if (url.pathname === "/api/auth/session") {
        return Response.json({ authenticated: sessions.has(bearer) });
      }
      if (url.pathname.startsWith("/api/auth/websocket-ticket/") && sessions.has(bearer)) {
        const use = url.pathname.split("/").at(-1);
        issuedTicketUses.push(use);
        const ticket = `${crypto.randomUUID()}.${crypto.randomUUID()}`;
        tickets.set(ticket, { use, bearer });
        return Response.json({ ticket });
      }
      const ticket = url.searchParams.get("wsTicket");
      const issued = tickets.get(ticket);
      if (url.pathname === "/ws") rpcChecks++;
      if (!issued) return new Response(null, { status: 401 });
      if (url.pathname === "/ws" && !refuseRpc && issued.use === "rpc" &&
          url.searchParams.get("orchestrationProtocol") === "2" &&
          server.upgrade(req, { data: { type: "rpc", scopes: sessions.get(issued.bearer) } })) return;
      if (url.pathname === "/api/preview/tunnel" && issued.use === "media" &&
          Number(url.searchParams.get("port")) === listenerPort &&
          sessions.get(issued.bearer).includes("terminal:operate") &&
          server.upgrade(req, { data: { type: "media" } })) return;
      return new Response(null, { status: 403 });
    },
    websocket: {
      open(ws) {
        upgrades.add(ws);
        if (ws.data.type === "rpc") return;
        const stream = createConnection({ host: "127.0.0.1", port: listenerPort });
        sockets.set(ws, stream);
        stream.on("data", (data) => {
          tunnelOutputBytes += data.length;
          ws.sendBinary(data);
          if (closeAfterEcho) ws.close();
        });
        stream.on("error", () => ws.close());
        stream.on("close", () => ws.close());
      },
      message(ws, message) {
        if (ws.data.type === "media") {
          sockets.get(ws).write(message);
          return;
        }
        const { id, tag, payload } = JSON.parse(message);
        let value;
        if (tag === "peerLinks.list") {
          value = { links: [{ environmentId: peer.id, access: "auto", status: "reachable" }] };
        } else if (tag === "peerLinks.pairClient" && payload.environmentId === peer.id) {
          const target = { environmentId: peer.id, urls: [peer.origin] };
          if (unsupported) value = { ...target, type: "unsupported", reason: "link_access" };
          else {
            const credential = crypto.randomUUID();
            peer.redeem.set(credential, ws.data.scopes);
            value = { ...target, type: "credential", credential };
          }
        }
        ws.send(JSON.stringify([{ _tag: "Exit", requestId: id, exit: { _tag: "Success", value } }]));
      },
      close(ws) {
        upgrades.delete(ws);
        sockets.get(ws)?.destroy();
        sockets.delete(ws);
      },
    },
  });
  return {
    id, origin: server.url.origin, redeem, exchanges, issuedTicketUses,
    get rpcChecks() { return rpcChecks; },
    get tunnelOutputBytes() { return tunnelOutputBytes; },
    link(to) { peer = to; },
    tunnel(port) { listenerPort = port; },
    close() {
      for (const ws of upgrades) ws.close();
      for (const socket of sockets.values()) socket.destroy();
      server.stop(true);
    },
  };
}

test("chat accepts a delegated thread ID with literal percent escapes", async () => {
  const local = fakeT3("local");
  try {
    const id = `thread:delegated-task:command%3Amcp%3A${"a".repeat(36)}%3Adelegate-task%3Arelease-notes-${"b".repeat(40)}`;
    const child = Bun.spawn([
      process.execPath, new URL("./probe.mjs", import.meta.url).pathname,
      "--manual", "chat", "--local-origin", local.origin, "--local-id", "local",
      "--peer-id", "remote", "--thread", id, "--webview", "unused",
    ], { stdin: Buffer.from(""), stderr: "pipe", stdout: "ignore" });
    expect(await new Response(child.stderr).text()).toBe("Provide one local pairing code via stdin\n");
    expect(await child.exited).toBe(1);
    expect(local.exchanges).toEqual([]);
  } finally {
    local.close();
  }
});

test("pairs and carries binary bytes in both directions with independent destination validation", async () => {
  const a = fakeT3("a");
  const b = fakeT3("b");
  a.link(b);
  b.link(a);
  const observations = [];
  const log = (entry) => observations.push(entry);
  try {
    for (const [source, destination] of [[a, b], [b, a]]) {
      const listener = await listen(destination.origin, log);
      destination.tunnel(listener.port);
      try {
        const local = await exchange(source.origin, "local-pairing");
        const paired = await pair(source.origin, local.token, destination.id, log);
        const remote = await exchange(paired.remote, paired.credential);
        expect(await request(destination.origin, "/api/auth/session", { token: remote.token }))
          .toEqual({ authenticated: true });
        const before = destination.rpcChecks;
        await probeTunnel(destination.origin, remote.token, listener.port, { idle: 0.02, log });
        expect(destination.rpcChecks - before).toBe(1);
      } finally { listener.close(); }
    }
    expect(observations.filter((entry) => entry.phase === "after idle")).toHaveLength(2);
    expect(observations.filter((entry) => entry.validAccepted || entry.phase === "initial")).toEqual([
      { validAccepted: true },
      { phase: "initial", binaryRoundTripBytes: 64 },
      { validAccepted: true },
      { phase: "initial", binaryRoundTripBytes: 64 },
    ]);
  } finally { a.close(); b.close(); }
});

test("closes a tunnel without sending bytes when the destination refuses its RPC ticket", async () => {
  const destination = fakeT3("destination", { refuseRpc: true });
  const observations = [];
  const log = (entry) => observations.push(entry);
  const listener = await listen(destination.origin, log);
  destination.tunnel(listener.port);
  try {
    const session = await exchange(destination.origin, "local-pairing");
    await expect(probeTunnel(destination.origin, session.token, listener.port, { log }))
      .rejects.toThrow("Tunnel closed during binary read");
    expect(destination.issuedTicketUses).toEqual(["rpc", "media"]);
    expect(destination.rpcChecks).toBe(1);
    expect(destination.tunnelOutputBytes).toBe(0);
    expect(observations[0]).toEqual({ validAccepted: false, failurePhase: "upgrade" });
  } finally { listener.close(); destination.close(); }
});

test("carries bytes through the passive probe without minting a destination RPC ticket", async () => {
  const a = fakeT3("a");
  const b = fakeT3("b");
  a.link(b);
  const listener = await listen(undefined, () => {}, { echoOnly: true });
  b.tunnel(listener.port);
  const observations = [];
  try {
    const local = await exchange(a.origin, "local-pairing");
    const peer = await pair(a.origin, local.token, b.id, () => {});
    const session = await exchange(peer.remote, peer.credential);
    await probeTunnel(peer.remote, session.token, listener.port, {
      echoOnly: true,
      log: (entry) => observations.push(entry),
    });
    expect(observations).toContainEqual({ phase: "initial", binaryRoundTripBytes: 64 });
    expect(b.issuedTicketUses).toEqual(["media"]);
  } finally { listener.close(); a.close(); b.close(); }
});

test("does not pass a hold after the tunnel closes on the initial echo", async () => {
  const destination = fakeT3("destination", { closeAfterEcho: true });
  const log = () => {};
  const listener = await listen(undefined, log, { echoOnly: true });
  destination.tunnel(listener.port);
  try {
    const session = await exchange(destination.origin, "local-pairing");
    await expect(probeTunnel(destination.origin, session.token, listener.port, {
      echoOnly: true, hold: 1, log,
    })).rejects.toThrow(/Tunnel closed/);
    expect(destination.tunnelOutputBytes).toBe(64);
  } finally { listener.close(); destination.close(); }
});

test("prevents redemption at a mismatched environment and reports unsupported link access", async () => {
  for (const unsupported of [false, true]) {
    const a = fakeT3("a", { unsupported });
    const b = fakeT3("b", { wrongIdentity: true });
    a.link(b);
    try {
      const local = await exchange(a.origin, "local-pairing");
      await expect(pair(a.origin, local.token, b.id, () => {})).rejects.toThrow(
        unsupported ? "link_access" : "No returned address answered",
      );
      expect(b.exchanges).toEqual([]);
    } finally { a.close(); b.close(); }
  }
});

test("reports tunnel refusal when the minted session lacks terminal permission", async () => {
  const a = fakeT3("a");
  const b = fakeT3("b");
  a.link(b);
  const listener = await listen(b.origin, () => {});
  b.tunnel(listener.port);
  try {
    const local = await exchange(a.origin, "local-pairing", "access:write access:read");
    const paired = await pair(a.origin, local.token, b.id, () => {});
    const remote = await exchange(paired.remote, paired.credential);
    expect(local.scopes).not.toContain("terminal:operate");
    expect(remote.scopes).not.toContain("terminal:operate");
    await expect(probeTunnel(b.origin, remote.token, listener.port, { log() {} })).rejects.toThrow(
      "WebSocket handshake failed",
    );
  } finally { listener.close(); a.close(); b.close(); }
});

test("keeps credentials at the checked origin when a server redirects", async () => {
  let requests = 0;
  const wrong = Bun.serve({
    hostname: "127.0.0.1", port: 0,
    fetch() { requests++; return new Response(null, { status: 403 }); },
  });
  const redirect = Bun.serve({
    hostname: "127.0.0.1", port: 0,
    fetch() { return Response.redirect(wrong.url, 307); },
  });
  try {
    await expect(exchange(redirect.url.origin, "fake-credential")).rejects.toThrow("no HTTP response");
    await expect(openSocket(socketUrl(redirect.url.origin, "/ws", "fake-ticket")))
      .rejects.toThrow("WebSocket handshake failed");
    expect(requests).toBe(0);
  } finally { redirect.stop(true); wrong.stop(true); }
});
