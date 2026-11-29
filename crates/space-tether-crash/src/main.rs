//! Headless coredump watcher (systemd --user daemon). Phase 4.

/// journald MESSAGE_ID for systemd-coredump events.
const COREDUMP_MESSAGE_ID: &str = "fc2e22bc6ee647b6b90729ab34a250b1";

fn main() {
    println!("space-tether-crash: not implemented yet (MESSAGE_ID={COREDUMP_MESSAGE_ID})");
}
