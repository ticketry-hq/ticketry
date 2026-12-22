import { setTimeout as sleep } from "node:timers/promises";

// Register before sending start. The notifications and RPC result are independent.
export async function negotiate({ call, conn, peer, waitFor, initialItems, timeoutMs = 20000 }) {
  const threadId = call.relayThreadId;
  const forRelay = (params) => params.threadId === threadId;
  const signal = (name) => waitFor("thread/realtime/" + name, timeoutMs, forRelay);
  const failed = Promise.race([signal("error"), signal("closed")]).then(() => {
    throw new Error("voice session ended during negotiation");
  });
  const answer = signal("sdp").then(async ({ sdp }) => {
    await call.ensureSelected();
    await peer.answer(sdp);
  });
  const started = signal("started");
  const accepted = conn.request(
    "thread/realtime/start",
    {
      threadId,
      outputModality: "audio",
      version: "v3",
      includeStartupContext: false,
      voiceSessionId: call.binding.callId,
      transport: { type: "webrtc", sdp: peer.offer },
      initialItems,
      clientManagedHandoffs: true,
      delegationAckFiller: false,
      flushTranscriptTailOnSessionEnd: false,
    },
    timeoutMs,
  );
  const [session] = await Promise.race([Promise.all([started, accepted, answer]), failed]);
  if (session.version !== "v3") throw new Error("unsupported realtime version");
  for (let i = 0; i < 20 && call.live; i++) {
    const stats = await Promise.race([peer.stats(), failed]);
    if (
      stats.connection === "connected" &&
      stats.dcOpen &&
      stats.inboundTrack &&
      stats.inbound?.packets > 0
    ) {
      await call.ensureSelected();
      if (!call.live) break;
      call.state = "connected";
      return {
        usable: true,
        version: session.version,
        ice: stats.ice,
        dcOpen: true,
        inboundPackets: stats.inbound.packets,
      };
    }
    await Promise.race([sleep(500), failed]);
  }
  throw new Error("no usable audio path");
}
