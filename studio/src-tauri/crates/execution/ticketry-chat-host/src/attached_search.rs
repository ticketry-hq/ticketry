//! Finding the user's own T3 Code again after it moved (plan S9). When the
//! saved origin stops answering, or answers with another environment, the
//! descriptor is read with no credential (plan D20) on each port of the
//! search range, on the saved scheme and host, and the lowest port whose
//! environment is the record's wins. The range comes from the caller (plan
//! D19): this crate holds no default, and an empty range finds nothing.

use std::ops::RangeInclusive;

use futures_util::future::join_all;

use crate::attached_auth_http::{read_descriptor, DescriptorRead};

/// The origin on another port of `range` whose descriptor names
/// `environment_id`, if any. `saved_origin`'s own port is skipped.
pub(crate) async fn find_moved_server(
    saved_origin: &str,
    environment_id: &str,
    range: &RangeInclusive<u16>,
) -> Option<String> {
    let saved = reqwest::Url::parse(saved_origin).ok()?;
    let saved_port = saved.port_or_known_default();
    let candidates: Vec<String> = range
        .clone()
        .filter(|port| Some(*port) != saved_port)
        .filter_map(|port| {
            let mut candidate = saved.clone();
            candidate.set_port(Some(port)).ok()?;
            Some(candidate.origin().ascii_serialization())
        })
        .collect();
    // The reads run together so one silent port does not hold up the rest.
    let answers = join_all(candidates.iter().map(|origin| read_descriptor(origin))).await;
    candidates
        .into_iter()
        .zip(answers)
        .find_map(|(origin, answer)| match answer {
            DescriptorRead::Answered(descriptor) if descriptor.environment_id == environment_id => {
                Some(origin)
            }
            _ => None,
        })
}
