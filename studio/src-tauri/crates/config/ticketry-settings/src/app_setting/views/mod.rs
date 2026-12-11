mod update_background;
mod update_global_mcp_setup;
mod update_instant_launch;
mod update_keybindings;
mod update_resume_point;
mod update_remote_launch;

use seaography::Builder;

pub(super) fn register(builder: &mut Builder) {
    update_background::register(builder);
    update_global_mcp_setup::register(builder);
    update_instant_launch::register(builder);
    update_keybindings::register(builder);
    update_resume_point::register(builder);
    update_remote_launch::register(builder);
}
