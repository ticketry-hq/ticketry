//! Move routing between two product boards through a fake T3 Code: Board
//! commands, code transfer, the destination's fresh chat and the source's
//! settlement all run through production code.

#[allow(dead_code, unused_imports)]
#[path = "../../../../../../tests/common/board_backend/mod.rs"]
mod board_backend;
mod conflict_tests;
mod fake_t3;
mod fixture;
mod hazard_tests;
mod send_to_tests;
