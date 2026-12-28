//! The choices more than one command takes, as they are typed.

use bigpace_engine::task::{Effort, Finish, Model};
use clap::ValueEnum;

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum FinishArg {
    /// Open a pull request that you merge
    Pr,
    /// Merged once the checks pass, by GitHub or else by the app
    AutoMerge,
    /// Merge into your integration branch once CI passes
    DevBranch,
    /// No pull request
    KeepBranch,
}

impl From<FinishArg> for Finish {
    fn from(arg: FinishArg) -> Self {
        match arg {
            FinishArg::Pr => Finish::PullRequest,
            FinishArg::AutoMerge => Finish::AutoMerge,
            FinishArg::DevBranch => Finish::DevBranch,
            FinishArg::KeepBranch => Finish::KeepBranch,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum ModelArg {
    Haiku,
    Sonnet,
    Opus,
    Fable,
}

impl From<ModelArg> for Model {
    fn from(arg: ModelArg) -> Self {
        match arg {
            ModelArg::Haiku => Model::Haiku,
            ModelArg::Sonnet => Model::Sonnet,
            ModelArg::Opus => Model::Opus,
            ModelArg::Fable => Model::Fable,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum EffortArg {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl From<EffortArg> for Effort {
    fn from(arg: EffortArg) -> Self {
        match arg {
            EffortArg::Low => Effort::Low,
            EffortArg::Medium => Effort::Medium,
            EffortArg::High => Effort::High,
            EffortArg::Xhigh => Effort::Xhigh,
            EffortArg::Max => Effort::Max,
        }
    }
}
