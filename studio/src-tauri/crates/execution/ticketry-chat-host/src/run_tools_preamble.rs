//! The fixed text that tells a chat-hosted agent which MCP server carries
//! its run's Ticketry tools (D-7), and when to hand a subtask to a child
//! thread through Ticketry instead of T3 (CDN-4087). Workflow prompts keep
//! naming tools bare; this preamble comes first in a ticket Chat's first
//! message.

pub(crate) fn run_tools_preamble(server_name: &str) -> String {
    format!(
        "Ticketry tools for this run are on the MCP server named {server_name}. \
         In Claude they appear as mcp__{server_name}__<tool>. Use that server for every \
         Ticketry call in this run; a server named ticketry, if present, is not this run's. \
         To hand one of this ticket's existing subtasks to a child thread, call \
         delegate_to_subtask with the subtask, a brief and a request id you keep for retries: \
         the child then runs that subtask's Chat. Delegate other work through T3 as usual.\n\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preamble_names_the_server_and_its_prefixed_tools() {
        assert_eq!(
            run_tools_preamble("ticketry-r7"),
            "Ticketry tools for this run are on the MCP server named ticketry-r7. In Claude \
             they appear as mcp__ticketry-r7__<tool>. Use that server for every Ticketry call \
             in this run; a server named ticketry, if present, is not this run's. To hand one \
             of this ticket's existing subtasks to a child thread, call delegate_to_subtask with \
             the subtask, a brief and a request id you keep for retries: the child then runs \
             that subtask's Chat. Delegate other work through T3 as usual.\n\n"
        );
    }
}
