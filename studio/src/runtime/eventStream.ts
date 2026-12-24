/** Read a `data: <frame>\n\n` response, frame by frame, until it ends or is aborted. */
export async function readEventStream(
  response: Response,
  onFrame: (frame: string) => void,
  signal: AbortSignal,
): Promise<void> {
  const reader = response.body?.getReader();
  if (!reader) throw new Error("The event stream response has no body.");
  const decoder = new TextDecoder();
  let buffered = "";
  while (!signal.aborted) {
    const { done, value } = await reader.read();
    buffered += decoder.decode(value, { stream: !done });
    let boundary = buffered.indexOf("\n\n");
    while (boundary >= 0) {
      const event = buffered.slice(0, boundary);
      buffered = buffered.slice(boundary + 2);
      const frame = event
        .split("\n")
        .filter((line) => line.startsWith("data:"))
        .map((line) => line.slice(5).trimStart())
        .join("\n");
      if (frame) onFrame(frame);
      boundary = buffered.indexOf("\n\n");
    }
    if (done) return;
  }
}
