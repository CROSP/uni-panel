//! What a scope decides about how its tasks run.
//!
//! Resolution is a cascade: built-in defaults, then the process environment, then the stored
//! configuration of each scope a task sits in, general first.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::loop_mode::{
    DEFAULT_CONTEXT_PERCENT, LoopLadder, LoopLimits, LoopMode, LoopRung, env_flag,
};

/// A scope's own answers. `None` is not a value but a deferral to the scope above.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct PolicyOverride {
    pub ladder: Option<Vec<LoopRung>>,
    pub loop_mode: Option<LoopMode>,
    pub plan_first: Option<bool>,
    pub max_iterations: Option<u32>,
    #[ts(type = "number | null")]
    pub max_minutes: Option<i64>,
    #[ts(type = "number | null")]
    pub gap_minutes: Option<i64>,
    pub max_retries: Option<u32>,
    pub context_percent: Option<u32>,
}

impl PolicyOverride {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// The answers a task actually runs under, with every question settled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Policy {
    pub ladder: Vec<LoopRung>,
    pub loop_mode: LoopMode,
    pub plan_first: bool,
    pub max_iterations: u32,
    #[ts(type = "number")]
    pub max_minutes: i64,
    #[ts(type = "number")]
    pub gap_minutes: i64,
    pub max_retries: u32,
    pub context_percent: u32,
}

impl Policy {
    pub fn from_env() -> Self {
        let limits = LoopLimits::from_env();
        Self {
            ladder: LoopLadder::from_env().into_rungs(),
            loop_mode: LoopMode::env_default(),
            plan_first: env_flag("UNI_PLAN_FIRST").unwrap_or(true),
            max_iterations: limits.iterations,
            max_minutes: limits.minutes,
            gap_minutes: limits.gap_minutes,
            max_retries: limits.retries,
            context_percent: crate::loop_mode::env_context_percent()
                .unwrap_or(DEFAULT_CONTEXT_PERCENT),
        }
    }

    /// Scopes arrive general first, so the most specific one is applied last and wins.
    pub fn resolved<'a>(overrides: impl IntoIterator<Item = &'a PolicyOverride>) -> Self {
        let mut policy = Self::from_env();
        for over in overrides {
            policy.apply(over);
        }
        policy
    }

    fn apply(&mut self, over: &PolicyOverride) {
        if let Some(ladder) = &over.ladder {
            self.ladder = ladder.clone();
        }
        if let Some(mode) = over.loop_mode {
            self.loop_mode = mode;
        }
        if let Some(plan_first) = over.plan_first {
            self.plan_first = plan_first;
        }
        if let Some(v) = over.max_iterations {
            self.max_iterations = v;
        }
        if let Some(v) = over.max_minutes {
            self.max_minutes = v;
        }
        if let Some(v) = over.gap_minutes {
            self.gap_minutes = v;
        }
        if let Some(v) = over.max_retries {
            self.max_retries = v;
        }
        if let Some(v) = over.context_percent {
            self.context_percent = v;
        }
    }

    pub fn ladder(&self) -> LoopLadder {
        LoopLadder::from_rungs(self.ladder.clone())
    }

    pub fn limits(&self) -> LoopLimits {
        LoopLimits {
            iterations: self.max_iterations,
            minutes: self.max_minutes,
            gap_minutes: self.gap_minutes,
            retries: self.max_retries,
        }
    }

    /// Whether an agent that stopped this full should hand the task to the next one.
    pub fn context_is_spent(&self, total_tokens: u32, context_window: u32) -> bool {
        if context_window == 0 {
            return false;
        }
        u64::from(total_tokens) * 100 >= u64::from(context_window) * u64::from(self.context_percent)
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self::from_env()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rung(executor: &str) -> LoopRung {
        LoopRung {
            executor: executor.to_string(),
            variant: "DEFAULT".to_string(),
        }
    }

    #[test]
    fn the_most_specific_scope_wins_field_by_field() {
        let environment = PolicyOverride {
            ladder: Some(vec![rung("CLAUDE_CODE")]),
            max_iterations: Some(4),
            ..Default::default()
        };
        let project = PolicyOverride {
            ladder: Some(vec![rung("CODEX")]),
            ..Default::default()
        };

        let policy = Policy::resolved([&environment, &project]);
        assert_eq!(policy.ladder, vec![rung("CODEX")]);
        // The project said nothing about iterations, so the environment's answer stands.
        assert_eq!(policy.max_iterations, 4);
    }

    #[test]
    fn an_empty_override_changes_nothing() {
        let base = Policy::from_env();
        assert_eq!(Policy::resolved([&PolicyOverride::default()]), base);
        assert!(PolicyOverride::default().is_empty());
    }

    #[test]
    fn a_full_window_is_spent_and_a_missing_one_is_not() {
        let policy = Policy {
            context_percent: 80,
            ..Policy::from_env()
        };
        assert!(policy.context_is_spent(80, 100));
        assert!(!policy.context_is_spent(79, 100));
        assert!(!policy.context_is_spent(9_000, 0));
    }
}
