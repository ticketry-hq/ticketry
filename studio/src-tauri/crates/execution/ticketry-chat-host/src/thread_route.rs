//! The HTTP route of one T3 thread. The whole thread id is one path segment
//! and is encoded as JavaScript's `encodeURIComponent` does: T3 0.1.14
//! answered `thread_not_found` for a delegated child's raw id, and its own
//! delegated ids hold percent signs (CDN-4086).

/// `{origin}/api/orchestration/threads/{encoded thread id}`.
pub(crate) fn thread_route(origin: &str, thread_id: &str) -> String {
    format!(
        "{origin}/api/orchestration/threads/{}",
        encode_component(thread_id)
    )
}

/// `encodeURIComponent`: every byte outside `A-Z a-z 0-9 - _ . ! ~ * ' ( )`
/// becomes `%XX` of its UTF-8 encoding, upper case.
pub(crate) fn encode_component(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_is_encoded_as_encode_uri_component_does() {
        // The CDN-4086 command id and the ids T3 derived from it.
        assert_eq!(
            encode_component("act:/% #東京"),
            "act%3A%2F%25%20%23%E6%9D%B1%E4%BA%AC"
        );
        assert_eq!(encode_component("A-z_0.9!~*'()"), "A-z_0.9!~*'()");
    }

    #[test]
    fn the_whole_thread_id_is_one_segment() {
        assert_eq!(
            thread_route(
                "http://127.0.0.1:9",
                "thread:delegated-task:act%3A%2F%25%20%23%E6%9D%B1%E4%BA%AC"
            ),
            "http://127.0.0.1:9/api/orchestration/threads/\
             thread%3Adelegated-task%3Aact%253A%252F%2525%2520%2523%25E6%259D%25B1%25E4%25BA%25AC"
        );
        assert_eq!(
            thread_route("http://h", "8b0f-plain"),
            "http://h/api/orchestration/threads/8b0f-plain"
        );
    }
}
