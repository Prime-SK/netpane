//! Reusable Netpane monitoring engine and Windows Named Pipe IPC server/client.

pub mod engine;
pub mod ipc;

pub use engine::{default_db_path, NetpaneEngine};
