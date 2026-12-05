//! Self-continuing task iterations, selected by a suffix on the executor variant name.

use std::{env, fmt};

use chrono::{DateTime, Utc};

pub const DEFAULT_MAX_ITERATIONS: u32 = 10;
/// One night, so an unattended loop cannot outlive the sleep it was started for.
pub const DEFAULT_MAX_MINUTES: i64 = 480;
/// Iterations start seconds apart, so a gap this long means a human came back and the
/// time budget belongs to a new run rather than the one that ended yesterday.
pub const DEFAULT_GAP_MINUTES: i64 = 30;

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

    /// `UNI_LOOP_DEFAULT` turns looping on for variants that carry no suffix, so a task
    /// does not have to be started on a `_LOOP` profile to keep going.
    pub fn or_env_default(self) -> Self {
        if self.is_enabled() {
            return self;
        }
        match env::var("UNI_LOOP_DEFAULT")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("ralph") => Self::Ralph,
            Some("loop" | "follow_up" | "followup" | "1" | "true" | "on") => Self::FollowUp,
            _ => Self::Off,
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

/// An iteration that commits nothing is treated as "work finished", so these are
/// ceilings on a runaway loop, not the way a finished task ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopLimits {
    pub iterations: u32,
    /// Wall clock, not tokens: the agent reports no usable cost, and elapsed time is what
    /// an unattended overnight run actually has to be bounded by.
    pub minutes: i64,
    pub gap_minutes: i64,
}

impl Default for LoopLimits {
    fn default() -> Self {
        Self {
            iterations: DEFAULT_MAX_ITERATIONS,
            minutes: DEFAULT_MAX_MINUTES,
            gap_minutes: DEFAULT_GAP_MINUTES,
        }
    }
}

impl LoopLimits {
    pub fn from_env() -> Self {
        let fallback = Self::default();
        Self {
            iterations: env_number("UNI_LOOP_MAX_ITERATIONS").unwrap_or(fallback.iterations),
            minutes: env_number("UNI_LOOP_MAX_MINUTES").unwrap_or(fallback.minutes),
            gap_minutes: env_number("UNI_LOOP_GAP_MINUTES").unwrap_or(fallback.gap_minutes),
        }
    }

    /// Time is measured over the unbroken streak of agent runs, not from the task's birth,
    /// so a task picked up again days later gets a fresh budget instead of refusing to run.
    pub fn elapsed_minutes(&self, runs: &[AgentRun], now: DateTime<Utc>) -> i64 {
        let Some(last) = runs.last() else {
            return 0;
        };
        let mut streak_start = last.started_at;
        for pair in runs.windows(2).rev() {
            let (earlier, later) = (&pair[0], &pair[1]);
            let idle = later.started_at - earlier.completed_at.unwrap_or(earlier.started_at);
            if idle.num_minutes() > self.gap_minutes {
                break;
            }
            streak_start = earlier.started_at;
        }
        (now - streak_start).num_minutes()
    }

    pub fn exceeded_by(&self, iterations: u32, elapsed_minutes: i64) -> Option<LoopStop> {
        if iterations >= self.iterations {
            Some(LoopStop::IterationCeiling(self.iterations))
        } else if elapsed_minutes >= self.minutes {
            Some(LoopStop::TimeCeiling(self.minutes))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AgentRun {
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopStop {
    IterationCeiling(u32),
    TimeCeiling(i64),
}

impl fmt::Display for LoopStop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IterationCeiling(max) => write!(f, "hit its ceiling of {max} iterations"),
            Self::TimeCeiling(max) => write!(f, "ran past its ceiling of {max} minutes"),
        }
    }
}

fn env_number<T: std::str::FromStr + PartialOrd + Default>(key: &str) -> Option<T> {
    env::var(key)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|v: &T| *v > T::default())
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
    fn ceilings_stop_the_loop_and_say_which_one() {
        let limits = LoopLimits {
            iterations: 3,
            minutes: 60,
            ..LoopLimits::default()
        };
        assert_eq!(limits.exceeded_by(1, 10), None);
        assert_eq!(
            limits.exceeded_by(3, 10),
            Some(LoopStop::IterationCeiling(3))
        );
        assert_eq!(limits.exceeded_by(1, 60), Some(LoopStop::TimeCeiling(60)));
        assert_eq!(
            limits.exceeded_by(9, 999),
            Some(LoopStop::IterationCeiling(3))
        );
        assert!(LoopStop::TimeCeiling(60).to_string().contains("60 minutes"));
    }

    #[test]
    fn the_clock_restarts_when_a_human_comes_back() {
        let limits = LoopLimits::default();
        let t = |mins: i64| DateTime::<Utc>::UNIX_EPOCH + chrono::Duration::minutes(mins);
        let run = |start: i64, end: i64| AgentRun {
            started_at: t(start),
            completed_at: Some(t(end)),
        };

        let streak = [run(0, 5), run(6, 10), run(11, 15)];
        assert_eq!(limits.elapsed_minutes(&streak, t(20)), 20);

        let resumed = [run(0, 5), run(2000, 2005)];
        assert_eq!(limits.elapsed_minutes(&resumed, t(2010)), 10);

        assert_eq!(limits.elapsed_minutes(&[], t(99)), 0);
    }

    #[test]
    fn only_ralph_starts_fresh() {
        assert!(LoopMode::Ralph.starts_fresh_session());
        assert!(!LoopMode::FollowUp.starts_fresh_session());
        assert!(LoopMode::FollowUp.is_enabled());
        assert!(!LoopMode::Off.is_enabled());
    }
}
