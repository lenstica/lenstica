//! Where credentials are kept outside projects, one tool per module.

mod aws;
mod cargo;
mod docker;
mod gcloud;
mod kube;
mod npm;
mod shell;
mod ssh;
mod tokens;

pub(crate) use aws::*;
pub(crate) use cargo::*;
pub(crate) use docker::*;
pub(crate) use gcloud::*;
pub(crate) use kube::*;
pub(crate) use npm::*;
pub(crate) use shell::*;
pub(crate) use ssh::*;
pub(crate) use tokens::*;
