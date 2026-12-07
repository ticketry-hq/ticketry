//! The fixed text that tells a chat-hosted agent which MCP server carries
//! its run's Ticketry tools (D-7). Workflow prompts keep naming tools bare;
//! this preamble comes first in the run's first message.

pub(crate) fn run_tools_preamble(server_name: &str) -> String {
    format!(
        "Ticketry tools for this run are on the MCP server named {server_name}. \
         In Claude they appear as mcp__{server_name}__<tool>. Use that server for every \
         Ticketry call in this run; a server named ticketry, if present, is not this run's.\n\n"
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
             in this run; a server named ticketry, if present, is not this run's.\n\n"
        );
    }
}
