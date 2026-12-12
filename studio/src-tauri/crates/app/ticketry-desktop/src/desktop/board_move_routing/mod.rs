//! Move routing between two product boards through a fake T3 Code: Board
//! commands, code transfer, the destination's fresh chat and the source's
//! settlement all run through production code.

#[allow(dead_code, unused_imports)]
#[path = "../../../../../../tests/common/board_backend/mod.rs"]
mod board_backend;
mod checkout_tests;
mod conflict_tests;
mod fake_t3;
#[path = "../../../../../../tests/board_sync_tracer/t3_transport/fake_t3_code.rs"]
mod fake_t3_code;
mod fixture;
mod hazard_tests;
mod preview_tests;
mod push_tests;
mod send_to_tests;
