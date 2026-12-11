// Isolated proof client. Wire shapes follow ticketry-chat-host's attached auth,
// WebSocket ticket and Effect RPC envelope. No product state or CLI access.
export const descriptorPath = "/.well-known/t3/environment";
const protocol = "2";

export function originOf(input) {
  let url;
  try { url = new URL(input); } catch { throw new Error("Invalid HTTP origin"); }
  if (!["http:", "https:"].includes(url.protocol) || url.username || url.password ||
      url.pathname !== "/" || url.search || url.hash) {
    throw new Error("Expected a plain HTTP or HTTPS origin");
  }
  return url.origin;
}

export async function request(origin, path, { method = "GET", token, body } = {}) {
  const headers = { "x-t3-orchestration-protocol": protocol };
  if (token) headers.authorization = `Bearer ${token}`;
  if (body) headers["content-type"] = "application/x-www-form-urlencoded";
  let response;
  try {
    response = await fetch(origin + path, {
      method, headers, body, redirect: "error", signal: AbortSignal.timeout(8000),
    });
  } catch { throw new Error(`${path}: no HTTP response`); }
  if (!response.ok) {
    const challenge = /\bDPoP\b/i.test(response.headers.get("www-authenticate") ?? "");
    const reply = path === "/oauth/token" && response.status === 400
      ? await response.json().catch(() => null) : null;
    const reason = ["invalid_scope", "scope_not_granted"].includes(reply?.reason)
      ? `; reason: ${reply.reason}` : "";
    throw new Error(`${path}: HTTP ${response.status}; DPoP challenge: ${challenge}${reason}`);
  }
  try { return await response.json(); } catch { throw new Error(`${path}: invalid JSON`); }
}

export async function descriptor(origin, expectedId) {
  const value = await request(origin, descriptorPath);
  if (value.environmentId !== expectedId) throw new Error("Environment identity mismatch");
  if (String(value.orchestrationProtocolVersion) !== protocol) {
    throw new Error("Unsupported orchestration protocol for this probe");
  }
  return { version: value.serverVersion, protocol: Number(protocol) };
}

export async function ticket(origin, token, use) {
  let value;
  try {
    value = await request(origin, `/api/auth/websocket-ticket/${use}`, { method: "POST", token });
  } catch (error) {
    if (use !== "rpc" || !/HTTP (404|405);/.test(error.message)) throw error;
    value = await request(origin, "/api/auth/websocket-ticket", { method: "POST", token });
  }
  if (typeof value.ticket !== "string" || !value.ticket) throw new Error("Missing WebSocket ticket");
  return value.ticket;
}

export function socketUrl(origin, path, wsTicket, port) {
  const url = new URL(path, origin);
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  url.searchParams.set("wsTicket", wsTicket);
  if (path === "/ws") url.searchParams.set("orchestrationProtocol", protocol);
  if (port) url.searchParams.set("port", String(port));
  return url;
}

export function openSocket(url, onMessage) {
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(url);
    socket.binaryType = "arraybuffer";
    if (onMessage) socket.addEventListener("message", onMessage);
    const fail = () => {
      clearTimeout(timer);
      socket.close();
      reject(new Error(`${url.pathname}: WebSocket handshake failed`));
    };
    const timer = setTimeout(fail, 8000);
    socket.addEventListener("open", () => {
      clearTimeout(timer);
      socket.removeEventListener("error", fail);
      socket.removeEventListener("close", fail);
      resolve(socket);
    }, { once: true });
    socket.addEventListener("error", fail, { once: true });
    socket.addEventListener("close", fail, { once: true });
  });
}

export function rpc(socket, tag, payload, id) {
  return new Promise((resolve, reject) => {
    const finish = (error, value) => {
      clearTimeout(timer);
      socket.removeEventListener("message", receive);
      socket.removeEventListener("close", closed);
      if (error) reject(error);
      else resolve(value);
    };
    const closed = () => finish(new Error(`${tag}: RPC socket closed`));
    const timer = setTimeout(() => finish(new Error(`${tag}: timed out`)), 8000);
    function receive(event) {
      let data;
      try { data = JSON.parse(event.data); } catch { return; }
      for (const frame of Array.isArray(data) ? data : [data]) {
        if (frame._tag === "Ping") socket.send(JSON.stringify({ _tag: "Pong" }));
        if (frame._tag !== "Exit" || frame.requestId !== id) continue;
        if (frame.exit?._tag === "Success") finish(null, frame.exit.value);
        else finish(new Error(`${tag}: RPC was refused`));
      }
    }
    socket.addEventListener("message", receive);
    socket.addEventListener("close", closed, { once: true });
    socket.send(JSON.stringify({ _tag: "Request", id, tag, payload, headers: [] }));
  });
}

export async function pair(origin, token, expectedRemoteId, log, route) {
  const socket = await openSocket(socketUrl(origin, "/ws", await ticket(origin, token, "rpc")));
  let response;
  try {
    const { links } = await rpc(socket, "peerLinks.list", {}, "1");
    const link = links?.find((entry) => entry.environmentId === expectedRemoteId);
    if (!link) throw new Error("Expected environment missing from peerLinks.list");
    log({ access: link.access, linkStatus: link.status });
    response = await rpc(socket, "peerLinks.pairClient", { environmentId: expectedRemoteId }, "2");
  } finally { socket.close(); }
  if (response?.type !== "credential") {
    const reasons = ["link_access", "version", "refused", "unreachable"];
    throw new Error(`pairClient: ${reasons.includes(response?.reason) ? response.reason : "unexpected reply"}`);
  }
  if (response.environmentId !== expectedRemoteId || !response.credential ||
      !Array.isArray(response.urls)) {
    throw new Error("Pairing reply does not identify the expected environment");
  }
  for (const candidate of response.urls) {
    try {
      const remote = originOf(candidate);
      if (remote === origin || (route && remote !== route)) continue;
      const info = await descriptor(remote, expectedRemoteId);
      log({ remoteVersion: info.version, routeScheme: new URL(remote).protocol });
      return { remote, credential: response.credential };
    } catch { /* Try the next server-returned address without disclosing credentials. */ }
  }
  throw new Error("No returned address answered with the expected remote identity and protocol");
}

export async function exchange(origin, credential, scope) {
  const answer = await request(origin, "/oauth/token", {
    method: "POST",
    body: new URLSearchParams({
      grant_type: "urn:ietf:params:oauth:grant-type:token-exchange",
      subject_token: credential,
      subject_token_type: "urn:t3:params:oauth:token-type:environment-bootstrap",
      requested_token_type: "urn:ietf:params:oauth:token-type:access_token",
      client_label: "Ticketry two-Mac proof",
      ...(scope ? { scope } : {}),
    }),
  });
  if (answer.token_type !== "Bearer" || !answer.access_token) {
    throw new Error("OAuth did not return a usable bearer session");
  }
  return { token: answer.access_token, scopes: answer.scope?.split(/\s+/) ?? [] };
}
