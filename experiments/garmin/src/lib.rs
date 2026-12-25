//! Experiment for Salus: a read-only client for Garmin's Personal API.
//!
//! `client` is the only module that uses the network. `store` is the only one
//! that touches the disk. In the application they will be separate processes.

pub mod client;
pub mod endpoint;
pub mod extract;
pub mod store;
pub mod sync;
