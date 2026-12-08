//! Where the user's own T3 Code listens (plan D19). T3 Code starts at its
//! first port and moves up when that port is taken. The attached host reads
//! the descriptor on these ports, with no credential, only when its saved
//! server stops answering or turns out to be another environment (plan S9).
//! This file is the one non-test place that names them; the scan in
//! `ticketry-chat-host/tests/port_range_scan.rs` keeps it that way. No test
//! passes this range: tests use their own `FakeServer` ports.

/// T3 Code's ports: its first and the ten it moves up to.
pub(crate) const T3_CODE_SEARCH_PORTS: std::ops::RangeInclusive<u16> = 3773..=3783;
