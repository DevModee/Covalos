//! Native authority for the current workspace. The bridge supplies the root,
//! account, epoch and local plan. None of these come from a model.

pub mod arena;
pub mod cli;
pub mod commands;
pub mod companion;
pub mod context;
#[cfg(test)]
mod fixture;
pub mod lease;
mod paths;
pub use paths::check_source;
pub mod plans;
mod process;
pub mod shadow;
#[cfg(test)]
mod shadow_tests;
mod snapshot;
pub mod tasks;
#[cfg(test)]
mod tasks_tests;

pub type Result<T> = std::result::Result<T, String>;
