//! Resolve a pasted reference through a saved local My T3 Code connection.

use std::{borrow::Cow, path::PathBuf, sync::Arc};

use percent_encoding::percent_decode_str;

use crate::attached_auth_http::{read_loopback_descriptor, AuthCallError, DescriptorRead};
use crate::remote_chat_view::{valid_environment_id, valid_thread_id};
use crate::thread_projection::read_local_worktree_projection;
use crate::{AttachedHost, ChatEndpoint, SupervisedEndpoint, T3_PIN};

const INVALID_REFERENCE: &str = "Paste a local My T3 Code chat link or a valid thread ID.";
const UNVERIFIED_HOST: &str = "The local My T3 Code connection could not be verified.";

/// A chat title and checkout reported by the verified local T3 environment.
/// Workspace Runtime still validates the checkout and owns its registration.
#[derive(Debug)]
pub struct LocalWorktreeChat {
    pub title: String,
    pub checkout_path: PathBuf,
}

/// Resolve only through the attached environments supplied by the local app.
/// Accept a bare ID when there is one attachment, a local HTTP thread route
/// (including the legacy `/threads/` path), a scoped `t3-thread://v2/` link,
/// or the canonical `https://app.t3.codes/threads/` Copy thread link.
/// Link destinations are parsed as identities and never requested.
pub async fn resolve_local_worktree_chat<'a>(
    attached: impl IntoIterator<Item = &'a AttachedHost>,
    chat: &str,
) -> Result<LocalWorktreeChat, String> {
    let reference = ChatReference::parse(chat).ok_or(INVALID_REFERENCE)?;
    let mut candidates = attached.into_iter().filter(|host| match &reference.link {
        Some(link) => host
            .connection()
            .is_some_and(|connection| link.matches(&connection.origin, &connection.environment_id)),
        None => true,
    });
    let host = candidates.next().ok_or(UNVERIFIED_HOST)?;
    if candidates.next().is_some() {
        return Err("Paste a chat link to identify which My T3 Code connection to use.".into());
    }

    let endpoint = host.endpoint().ok_or(UNVERIFIED_HOST)?;
    let port = endpoint.loopback_http_port().ok_or(UNVERIFIED_HOST)?;
    if reference
        .link
        .is_some_and(|link| !link.matches(endpoint.origin(), endpoint.environment_id()))
    {
        return Err(UNVERIFIED_HOST.into());
    }

    let bearer = endpoint.bearer_token();
    for thread_id in [&reference.thread_id]
        .into_iter()
        .chain(reference.decoded_fallback.as_ref())
    {
        verify_attachment(host, &endpoint, port).await?;
        let thread = match read_local_worktree_projection(port, &bearer, thread_id).await {
            Ok(thread) if thread.id == *thread_id => thread,
            Err(AuthCallError::Refused { status: 404 }) => continue,
            Err(AuthCallError::Unauthorized) => {
                host.report_auth_expired(&bearer);
                return Err("Reconnect My T3 Code and try again.".into());
            }
            _ => break,
        };
        if !host.endpoint_is_attached(&endpoint) {
            return Err(UNVERIFIED_HOST.into());
        }
        let checkout_path = thread
            .worktree_path
            .filter(|path| !path.contains('\0'))
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or("This T3 Code chat has no local worktree path.")?;
        return Ok(LocalWorktreeChat {
            title: thread.title,
            checkout_path,
        });
    }
    Err("The exact chat could not be read from local My T3 Code.".into())
}

async fn verify_attachment(
    host: &AttachedHost,
    endpoint: &Arc<SupervisedEndpoint>,
    port: u16,
) -> Result<(), String> {
    if host.endpoint_is_attached(endpoint)
        && matches!(
            read_loopback_descriptor(port).await,
            DescriptorRead::Answered(descriptor)
                if descriptor.environment_id == endpoint.environment_id()
                    && descriptor.orchestration_protocol_version == T3_PIN.protocol
        )
        && host.endpoint_is_attached(endpoint)
    {
        Ok(())
    } else {
        Err(UNVERIFIED_HOST.into())
    }
}

struct ChatReference<'a> {
    thread_id: Cow<'a, str>,
    decoded_fallback: Option<Cow<'a, str>>,
    link: Option<ChatLink<'a>>,
}

struct ChatLink<'a> {
    origin: Option<String>,
    environment: &'a str,
}

impl ChatLink<'_> {
    fn matches(&self, origin: &str, environment: &str) -> bool {
        self.environment == environment
            && self.origin.as_deref().is_none_or(|saved| saved == origin)
    }
}

impl<'a> ChatReference<'a> {
    fn parse(chat: &'a str) -> Option<Self> {
        let chat = chat.trim();
        let chat = chat
            .strip_prefix('<')
            .and_then(|link| link.strip_suffix('>'))
            .filter(|link| link.contains("://"))
            .unwrap_or(chat);
        if let Some(path) = chat.strip_prefix("t3-thread://v2/") {
            let (environment, thread) = path.split_once('/')?;
            // T3 v2 links write opaque IDs verbatim. Its reader tries the
            // written spelling first, including literal percent escapes.
            let decoded_fallback = decode_segment(thread).filter(|decoded| decoded != thread);
            Self::scoped(None, environment, thread.into(), decoded_fallback)
        } else if let Some(path) = chat.strip_prefix("https://app.t3.codes/threads/") {
            let path = path.split_once('#').map_or(path, |(path, _)| path);
            let (environment, thread) = path.split_once('/')?;
            Self::scoped(None, environment, decode_segment(thread)?, None)
        } else if let Some(link) = chat.strip_prefix("http://") {
            // Split the literal path so URL normalization cannot hide extra
            // segments. localhost is a spelling alias for the saved loopback.
            let (authority, path) = link.split_once('/')?;
            let (host, port) = authority.split_once(':')?;
            let port_number = port.parse::<u16>().ok()?;
            if !matches!(host, "127.0.0.1" | "localhost")
                || port_number == 0
                || port != port_number.to_string()
            {
                return None;
            }
            let mut segments = path.split('/');
            let first = segments.next()?;
            let second = segments.next()?;
            let (environment, thread) = match segments.next() {
                None => (first, second),
                Some(thread) if first == "threads" && segments.next().is_none() => (second, thread),
                Some(_) => return None,
            };
            let origin = format!("http://127.0.0.1:{port_number}");
            Self::scoped(Some(origin), environment, decode_segment(thread)?, None)
        } else {
            let web_scheme = chat.split_once(':').is_some_and(|(scheme, _)| {
                scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
            });
            (!web_scheme && valid_thread_id(chat)).then(|| Self {
                thread_id: chat.into(),
                decoded_fallback: None,
                link: None,
            })
        }
    }

    fn scoped(
        origin: Option<String>,
        environment: &'a str,
        thread_id: Cow<'a, str>,
        decoded_fallback: Option<Cow<'a, str>>,
    ) -> Option<Self> {
        if !valid_environment_id(environment) || !valid_thread_id(&thread_id) {
            return None;
        }
        Some(Self {
            thread_id,
            decoded_fallback,
            link: Some(ChatLink {
                origin,
                environment,
            }),
        })
    }
}

fn decode_segment(segment: &str) -> Option<Cow<'_, str>> {
    let well_formed = segment
        .as_bytes()
        .split(|byte| *byte == b'%')
        .skip(1)
        .all(|entry| {
            entry
                .get(..2)
                .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
        });
    well_formed
        .then(|| percent_decode_str(segment).decode_utf8().ok())
        .flatten()
        .filter(|decoded| valid_thread_id(decoded))
}

#[cfg(test)]
#[path = "local_worktree_chat_tests.rs"]
mod tests;
