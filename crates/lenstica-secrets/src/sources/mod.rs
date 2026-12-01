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

pub(crate) use aws::{aws, aws_sign_in};
pub(crate) use cargo::cargo_credentials;
pub(crate) use docker::docker;
pub(crate) use gcloud::gcloud;
pub(crate) use kube::kube;
pub(crate) use npm::npmrc;
pub(crate) use shell::{shell_history, shell_startup};
pub(crate) use ssh::ssh;
pub(crate) use tokens::simple_token_files;
