//! The `lenstica` command line, around `main`.

mod args;
mod commands;
mod output;
mod run;

pub(crate) use args::{Cli, Command};
pub(crate) use run::run;
