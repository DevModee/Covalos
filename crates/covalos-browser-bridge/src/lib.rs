//! Host-side policy and IPC types for an embedded browser.
//!
//! Check the WebView's current top-level URL before dispatching a command.
//! Revalidate on navigation, and discard replies from earlier documents. Treat
//! page-originated IPC messages as untrusted data.

pub mod policy;
pub mod protocol;
pub mod shim;
