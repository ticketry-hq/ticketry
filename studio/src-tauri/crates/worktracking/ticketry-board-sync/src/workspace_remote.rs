//! The only repository address accepted by workspace presence.

use url::Url;

/// Project a configured Git remote to a network address without credentials
/// or client-specific options. A local remote has no board-visible address.
pub fn board_repository_address(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() > 2_048 || value.is_empty() || value.chars().any(char::is_whitespace) {
        return None;
    }
    if !value.contains("://") {
        return scp_address(value);
    }

    let mut url = Url::parse(value).ok()?;
    let scheme = url.scheme();
    if !matches!(scheme, "http" | "https" | "ssh" | "git") || url.host().is_none() {
        return None;
    }
    if url.path().is_empty() || url.path() == "/" {
        return None;
    }
    let retain_git_login = scheme == "ssh" && url.username() == "git";
    url.set_password(None).ok()?;
    if !retain_git_login {
        url.set_username("").ok()?;
    }
    url.set_query(None);
    url.set_fragment(None);
    Some(url.into())
}

fn scp_address(value: &str) -> Option<String> {
    let (peer, path) = value.split_once(':')?;
    let (login, host) = peer.rsplit_once('@').unwrap_or(("", peer));
    if host.is_empty()
        || !host.contains('.')
        || !host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        || !matches!(login, "" | "git")
        || path.is_empty()
        || path.starts_with('/')
        || path
            .bytes()
            .any(|byte| matches!(byte, b'\\' | b'?' | b'#' | b':' | b'%' | b'~'))
    {
        return None;
    }
    // Preserve SCP-style relative path semantics instead of turning it into
    // an absolute path in an ssh:// URL.
    Some(value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_addresses_drop_credentials_and_local_paths() {
        assert_eq!(
            board_repository_address(
                "https://secret:token@code.example/project/repo.git?auth=token#secret"
            ),
            Some("https://code.example/project/repo.git".into())
        );
        assert_eq!(
            board_repository_address("git@code.example:project/repo.git"),
            Some("git@code.example:project/repo.git".into())
        );
        for local in [
            "/Users/person/checkouts/repo",
            "../repo",
            "file:///Users/person/checkouts/repo",
            "ext::local-command /Users/person/checkouts/repo",
            "host:/Users/person/checkouts/repo",
            "C:/repo",
        ] {
            assert_eq!(board_repository_address(local), None, "{local}");
        }
    }
}
