//! infra

pub(crate) mod agent_files;
pub(crate) mod background;
pub(crate) mod branch_pin;
pub(crate) mod bus;
pub(crate) mod claude;
pub(crate) mod clip;
pub(crate) mod config;
pub(crate) mod editor;
#[cfg(test)]
pub(crate) mod fixture;
pub(crate) mod gh;
pub(crate) mod git;
pub(crate) mod glab;
pub(crate) mod home;
pub(crate) mod home_init;
pub(crate) mod keychain;
pub(crate) mod mcp_list;
pub(crate) mod model_reads;
pub(crate) mod models;
pub(crate) mod open_files;
pub(crate) mod portless;
pub(crate) mod process;
pub(crate) mod process_environ;
pub(crate) mod process_usage;
pub(crate) mod providers;
pub(crate) mod pty;
pub(crate) mod pushlock;
pub(crate) mod sandbox;
pub(crate) mod shim_forward;
pub(crate) mod shim_reads;
pub(crate) mod shim_writes;
pub(crate) mod skills;
pub(crate) mod spawn;
pub(crate) mod ssh;
pub(crate) mod stand_in;
pub(crate) mod stray_paths;
pub(crate) mod styles;
pub(crate) mod syntax;
pub(crate) mod terminal;
pub(crate) mod tools;
pub(crate) mod trackers;
pub(crate) mod unguarded;
pub(crate) mod update;
pub(crate) mod usage;
pub(crate) mod watch;
pub(crate) mod worktree_setup;

pub(crate) mod tutorial;

pub(crate) mod browser;

pub(crate) mod paths;
