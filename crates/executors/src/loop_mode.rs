//! Self-continuing task iterations, selected by a suffix on the executor variant name.

use std::env;

pub const DEFAULT_MAX_ITERATIONS: u32 = 10;

const FOLLOW_UP_SUFFIX: &str = "_LOOP";
const RALPH_SUFFIX: &str = "_RALPH";

const DEFAULT_FOLLOW_UP_PROMPT: &str = "Continue the plan. Pick the single next unfinished unit of work, complete it, and commit it. If every item in the plan is already complete, make no commits and reply DONE.";
const DEFAULT_RALPH_PROMPT: &str = "Read the plan and the current repository state. Pick the single next unfinished unit of work, complete it, and commit it. If every item in the plan is already complete, make no commits and reply DONE.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopMode {
    Off,
    /// Continue the same agent session; context carries over and relies on auto-compaction.
    FollowUp,
    /// Start a fresh agent session per iteration; durable state lives in the repo, not the context.
    Ralph,
}

impl LoopMode {
    pub fn from_variant(variant: Option<&str>) -> Self {
        let Some(variant) = variant else {
            return Self::Off;
        };
        let variant = variant.to_ascii_uppercase();
        if variant.ends_with(RALPH_SUFFIX) {
            Self::Ralph
        } else if variant.ends_with(FOLLOW_UP_SUFFIX) {
            Self::FollowUp
        } else {
            Self::Off
        }
    }

    pub fn is_enabled(&self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Fresh session per iteration, so the agent never inherits a full context window.
    pub fn starts_fresh_session(&self) -> bool {
        matches!(self, Self::Ralph)
    }

    pub fn prompt(&self) -> String {
        match self {
            Self::Off => String::new(),
            Self::FollowUp => env_prompt("UNI_LOOP_PROMPT", DEFAULT_FOLLOW_UP_PROMPT),
            Self::Ralph => env_prompt("UNI_RALPH_PROMPT", DEFAULT_RALPH_PROMPT),
        }
    }

    /// A fresh session inherits no conversation, so it has to be told the task again.
    /// A continued session already has it.
    pub fn compose_prompt(&self, task_prompt: Option<&str>) -> String {
        let instruction = self.prompt();
        match task_prompt.map(str::trim) {
            Some(task) if self.starts_fresh_session() && !task.is_empty() => {
                format!("{task}\n\n---\n\n{instruction}")
            }
            _ => instruction,
        }
    }
}

/// An iteration that commits nothing is treated as "work finished", so the only
/// cap needed here is a ceiling on runaway loops.
pub fn max_iterations() -> u32 {
    env::var("UNI_LOOP_MAX_ITERATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_ITERATIONS)
}

fn env_prompt(key: &str, fallback: &str) -> String {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_suffix_selects_mode() {
        assert_eq!(LoopMode::from_variant(None), LoopMode::Off);
        assert_eq!(LoopMode::from_variant(Some("BUILD")), LoopMode::Off);
        assert_eq!(
            LoopMode::from_variant(Some("BUILD_LOOP")),
            LoopMode::FollowUp
        );
        assert_eq!(
            LoopMode::from_variant(Some("POOL_BUILD_RALPH")),
            LoopMode::Ralph
        );
        assert_eq!(
            LoopMode::from_variant(Some("build_loop")),
            LoopMode::FollowUp
        );
    }

    #[test]
    fn fresh_sessions_get_the_task_restated() {
        let composed = LoopMode::Ralph.compose_prompt(Some("Migrate the ORM"));
        assert!(composed.starts_with("Migrate the ORM"));
        assert!(composed.ends_with(&LoopMode::Ralph.prompt()));

        assert_eq!(
            LoopMode::FollowUp.compose_prompt(Some("Migrate the ORM")),
            LoopMode::FollowUp.prompt()
        );
        assert_eq!(
            LoopMode::Ralph.compose_prompt(Some("   ")),
            LoopMode::Ralph.prompt()
        );
        assert_eq!(
            LoopMode::Ralph.compose_prompt(None),
            LoopMode::Ralph.prompt()
        );
    }

    #[test]
    fn only_ralph_starts_fresh() {
        assert!(LoopMode::Ralph.starts_fresh_session());
        assert!(!LoopMode::FollowUp.starts_fresh_session());
        assert!(LoopMode::FollowUp.is_enabled());
        assert!(!LoopMode::Off.is_enabled());
    }
}
