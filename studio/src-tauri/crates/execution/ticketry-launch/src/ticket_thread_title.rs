//! The title of a ticket's chat thread: `KEY · Name · Status`.
//!
//! The only place a ticket-thread title is formatted, so the title a thread
//! is created with and the one it is later renamed to cannot drift apart.

/// The separator between title parts: space, middle dot (U+00B7), space.
const SEPARATOR: &str = " · ";

/// The most characters of the ticket name a title keeps before `…`.
const NAME_LIMIT_CHARS: usize = 60;

/// Builds a ticket thread's title from the ticket key, the Work Item's name
/// and the workflow state. The name is trimmed, its whitespace runs are
/// collapsed to one space, and a name over 60 characters (`NAME_LIMIT_CHARS`) is
/// cut at a character boundary with `…` appended. The key and the status are
/// never shortened. An empty name or status is left out with its separator.
pub fn ticket_thread_title(key: &str, name: &str, status: &str) -> String {
    let name = shortened(&collapsed(name));
    [key.trim(), name.as_str(), status.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(SEPARATOR)
}

fn collapsed(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shortened(name: &str) -> String {
    if name.chars().count() <= NAME_LIMIT_CHARS {
        return name.to_owned();
    }
    let kept: String = name.chars().take(NAME_LIMIT_CHARS).collect();
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_is_key_name_and_status() {
        assert_eq!(
            ticket_thread_title("CDN-3647", "Title the thread", "Spec"),
            "CDN-3647 · Title the thread · Spec"
        );
    }

    #[test]
    fn an_empty_status_ends_the_title_at_the_name() {
        assert_eq!(ticket_thread_title("CDN-1", "Fix it", ""), "CDN-1 · Fix it");
        assert_eq!(
            ticket_thread_title("CDN-1", "Fix it", "  "),
            "CDN-1 · Fix it"
        );
    }

    #[test]
    fn an_empty_name_gives_key_and_status() {
        assert_eq!(ticket_thread_title("CDN-1", "", "Build"), "CDN-1 · Build");
        assert_eq!(
            ticket_thread_title("CDN-1", " \n\t ", "Build"),
            "CDN-1 · Build"
        );
        assert_eq!(ticket_thread_title("CDN-1", "", ""), "CDN-1");
    }

    #[test]
    fn whitespace_in_the_name_is_trimmed_and_collapsed() {
        assert_eq!(
            ticket_thread_title("CDN-1", "  Fix\n\nthe   thread\ttitle  ", "Build"),
            "CDN-1 · Fix the thread title · Build"
        );
    }

    #[test]
    fn a_name_of_exactly_sixty_characters_is_kept_whole() {
        let name = "a".repeat(60);
        assert_eq!(
            ticket_thread_title("CDN-1", &name, "Build"),
            format!("CDN-1 · {name} · Build")
        );
    }

    #[test]
    fn a_name_of_sixty_one_characters_is_cut_to_sixty_with_an_ellipsis() {
        let name = format!("{}b", "a".repeat(60));
        assert_eq!(
            ticket_thread_title("CDN-1", &name, "Build"),
            format!("CDN-1 · {}… · Build", "a".repeat(60))
        );
    }

    #[test]
    fn a_cut_that_ends_on_a_space_drops_it_before_the_ellipsis() {
        let name = format!("{} tail", "w".repeat(59));
        assert_eq!(
            ticket_thread_title("CDN-1", &name, "Build"),
            format!("CDN-1 · {}… · Build", "w".repeat(59))
        );
    }

    #[test]
    fn multi_byte_and_emoji_names_are_cut_on_a_character_boundary() {
        let accented = "é".repeat(61);
        assert_eq!(
            ticket_thread_title("CDN-1", &accented, "Build"),
            format!("CDN-1 · {}… · Build", "é".repeat(60))
        );
        let emoji = format!("{}🚀🚀", "x".repeat(59));
        assert_eq!(
            ticket_thread_title("CDN-1", &emoji, "Build"),
            format!("CDN-1 · {}🚀… · Build", "x".repeat(59))
        );
    }

    #[test]
    fn the_key_and_status_are_never_shortened() {
        let status = "S".repeat(80);
        let title = ticket_thread_title("CDN-1", &"n".repeat(70), &status);
        assert!(title.starts_with("CDN-1 · "));
        assert!(title.ends_with(&format!("… · {status}")));
    }
}
