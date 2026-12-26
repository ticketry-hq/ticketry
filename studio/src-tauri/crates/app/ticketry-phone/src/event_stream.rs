//! Reads the phone link's event stream from raw network chunks.

/// Collects `data:` lines into frames. Chunks may split anywhere, even inside
/// one character, so bytes are decoded only once a whole line has arrived.
#[derive(Default)]
pub(crate) struct EventStreamParser {
    line: Vec<u8>,
    frame: Option<String>,
}

impl EventStreamParser {
    /// Returns every frame this chunk completes. Comments, such as the
    /// keep-alives, complete nothing.
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        let mut frames = Vec::new();
        for byte in chunk {
            if *byte != b'\n' {
                self.line.push(*byte);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = String::from_utf8_lossy(&line);
            let line = line.strip_suffix('\r').unwrap_or(&line);
            if line.is_empty() {
                frames.extend(self.frame.take());
            } else if let Some(data) = line.strip_prefix("data:") {
                self.add(data.strip_prefix(' ').unwrap_or(data));
            }
        }
        frames
    }

    fn add(&mut self, data: &str) {
        match &mut self.frame {
            Some(frame) => {
                frame.push('\n');
                frame.push_str(data);
            }
            None => self.frame = Some(data.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = ": keep-alive\n\ndata: {\"a\":\"\u{e9}\"}\n\ndata: one\ndata: two\n\n: keep-alive\n\ndata:last\r\n\r\ndata: unfinished";

    #[test]
    fn frames_are_the_same_wherever_the_network_splits_them() {
        let expected = vec!["{\"a\":\"\u{e9}\"}", "one\ntwo", "last"];
        for size in 1..=STREAM.len() {
            let mut parser = EventStreamParser::default();
            let frames: Vec<String> = STREAM
                .as_bytes()
                .chunks(size)
                .flat_map(|chunk| parser.push(chunk))
                .collect();
            assert_eq!(frames, expected, "chunks of {size}");
        }
    }
}
