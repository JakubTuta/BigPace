//! Big Pace engine. Code decides what happens to a task; agents only do the work inside a step.

pub mod actions;
pub mod agent;
pub mod checks;
pub mod claude;
pub mod commands;
pub mod detail;
pub mod git;
pub mod github;
pub mod models;
pub mod newtask;
pub mod notices;
pub mod overview;
pub mod pipeline;
pub mod process;
pub mod projects;
pub mod prompts;
pub mod protect;
pub mod publish;
pub mod runtime;
pub mod sandbox;
pub mod state;
pub mod stats;
pub mod store;
pub mod task;
pub mod tools;
pub mod worker;
