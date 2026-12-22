// Runs only in the main Studio webview of the desktop acceptance build.
// Synthetic speech exercises the actual WebRTC transport without recording a room.
(() => {
  let pc, context, source, events, player, interval;
  let energyFrames = 0, peak = 0, inboundTrack = false;
  function stop() {
    clearInterval(interval);
    if (player) {
      player.pause();
      player.srcObject = null;
    }
    source?.stream.getTracks().forEach(track => track.stop());
    pc?.getReceivers().forEach(receiver => receiver.track?.stop());
    events?.close();
    pc?.close();
    context?.close();
    return { released: !pc || (pc.signalingState === "closed" && !source?.stream.active) };
  }

  async function offer() {
    if (pc || typeof RTCPeerConnection !== "function") return { error: "WebRTC unavailable" };
    pc = new RTCPeerConnection();
    context = new AudioContext();
    source = context.createMediaStreamDestination();
    pc.addTrack(source.stream.getAudioTracks()[0], source.stream);
    events = pc.createDataChannel("oai-events");
    pc.ontrack = ({ track }) => {
      const stream = new MediaStream([track]);
      player = new Audio();
      player.srcObject = stream;
      player.muted = true;
      player.play().catch(() => {});
      const analyser = context.createAnalyser();
      context.createMediaStreamSource(stream).connect(analyser);
      // Keep WebKit pulling samples even when no local speaker is playing.
      const silent = context.createGain();
      silent.gain.value = 0;
      analyser.connect(silent).connect(context.destination);
      const samples = new Float32Array(analyser.fftSize);
      interval = setInterval(() => {
        analyser.getFloatTimeDomainData(samples);
        const rms = Math.sqrt(samples.reduce((sum, s) => sum + s * s, 0) / samples.length);
        peak = Math.max(peak, rms);
        if (rms > 0.01) energyFrames++;
      }, 50);
      inboundTrack = true;
    };
    await pc.setLocalDescription(await pc.createOffer());
    if (pc.iceGatheringState !== "complete") await new Promise(resolve => {
      pc.onicegatheringstatechange = () => pc.iceGatheringState === "complete" && resolve();
      setTimeout(resolve, 3000);
    });
    return { offer: pc.localDescription.sdp };
  }

  async function handle({ op, value }) {
    switch (op) {
      case "offer": return offer();
      case "answer":
        await pc.setRemoteDescription({ type: "answer", sdp: value });
        return { ok: true };
      case "stats": {
        let packets = 0, energy = 0;
        (await pc.getStats()).forEach(row => {
          if (row.type === "inbound-rtp" && row.kind === "audio") {
            packets += row.packetsReceived;
            energy += row.totalAudioEnergy ?? 0;
          }
        });
        return { inbound: { packets, energy }, connection: pc.connectionState, ice: pc.iceConnectionState,
          dcOpen: events.readyState === "open", inboundTrack, energyFrames, peak, audio: context.state };
      }
      case "speak": {
        await context.resume();
        const sound = context.createBufferSource();
        sound.buffer = await context.decodeAudioData(Uint8Array.from(atob(value), c => c.charCodeAt(0)).buffer);
        sound.connect(source);
        await new Promise(resolve => { sound.onended = resolve; sound.start(); });
        return { ok: true };
      }
      case "stop": return stop();
    }
  }

  window.addEventListener("pagehide", stop, { once: true });
  window.__voiceProof = {
    stop,
    run(request) {
      this.result = null;
      handle(request).then(result => { this.result = result; }, () => {
        stop();
        this.result = { error: "Studio media operation failed" };
      });
    },
  };
})();
