//! Development-only helper: mint a run grant for an existing agent run so a
//! stuck run can end itself through the MCP socket. Never shipped.
use ticketry_runs::RunAuthority;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let agent_run_id = std::env::args().nth(1).ok_or("agent_run_id required")?;
    let database =
        sea_orm::Database::connect("sqlite:/Users/karthik/.config/ticketry/state.db").await?;
    let authority = RunAuthority::persistent(
        database,
        std::path::Path::new("/Users/karthik/.config/ticketry"),
    )?;
    let issued = authority
        .issue(&agent_run_id, ticketry_mcp::allowed_provider_operations())
        .await
        .map_err(|failure| failure.0.to_string())?;
    println!("{issued}");
    Ok(())
}
