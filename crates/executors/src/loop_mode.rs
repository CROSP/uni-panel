//! Self-continuing task iterations, selected by a suffix on the executor variant name.

use std::{env, fmt};

use chrono::{DateTime, Utc};

pub const DEFAULT_MAX_ITERATIONS: u32 = 10;
/// One night, so an unattended loop cannot outlive the sleep it was started for.
pub const DEFAULT_MAX_MINUTES: i64 = 480;
/// Iterations start seconds apart, so a gap this long means a human came back and the
/// time budget belongs to a new run rather than the one that ended yesterday.
pub const DEFAULT_GAP_MINUTES: i64 = 30;
/// A crash at 2am should not cost the whole night, but a loop that only ever fails
/// should not keep paying for it either.
pub const DEFAULT_MAX_RETRIES: u32 = 2;
/// A day, so a night the panel slept through is resumed but last week's is left alone.
pub const DEFAULT_RESUME_MINUTES: i64 = 1440;
/// Moving down the ladder costs a fresh session, so the bar is "nearly full", not "full".
pub const DEFAULT_CONTEXT_PERCENT: u32 = 80;

const FOLLOW_UP_SUFFIX: &str = "_LOOP";
const RALPH_SUFFIX: &str = "_RALPH";

const DEFAULT_FOLLOW_UP_PROMPT: &str = "Continue {file}. Do the first unticked box, tick it in {file}, and commit both in one commit. If every box is already ticked, make no commits and reply DONE.";
const DEFAULT_RALPH_PROMPT: &str = "Read {file} and the current repository state. Do the first unticked box, tick it in {file}, and commit both in one commit. If every box is already ticked, make no commits and reply DONE.";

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

    /// What an iteration is told to do. A fresh session has to be sent to the repository to
    /// find out where the work stands; a continued one watched itself get there.
    pub fn instruction(fresh_session: bool) -> String {
        let instruction = if fresh_session {
            env_prompt("UNI_RALPH_PROMPT", DEFAULT_RALPH_PROMPT)
        } else {
            env_prompt("UNI_LOOP_PROMPT", DEFAULT_FOLLOW_UP_PROMPT)
        };
        instruction.replace("{file}", &crate::plan_first::plan_file())
    }

    /// A fresh session inherits no conversation, so it has to be told the task again.
    /// A continued session already has it.
    pub fn compose_prompt(&self, task_prompt: Option<&str>, fresh_session: bool) -> String {
        if matches!(self, Self::Off) {
            return String::new();
        }
        let instruction = Self::instruction(fresh_session);
        match task_prompt.map(str::trim) {
            Some(task) if fresh_session && !task.is_empty() => {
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
    /// Consecutive failed iterations tolerated before the loop gives up.
    pub retries: u32,
}

impl Default for LoopLimits {
    fn default() -> Self {
        Self {
            iterations: DEFAULT_MAX_ITERATIONS,
            minutes: DEFAULT_MAX_MINUTES,
            gap_minutes: DEFAULT_GAP_MINUTES,
            retries: DEFAULT_MAX_RETRIES,
        }
    }
}

impl LoopLimits {
    pub fn from_env() -> Self {
        let fallback = Self::default();
        Self {
            iterations: positive("UNI_LOOP_MAX_ITERATIONS").unwrap_or(fallback.iterations),
            minutes: positive("UNI_LOOP_MAX_MINUTES").unwrap_or(fallback.minutes),
            gap_minutes: positive("UNI_LOOP_GAP_MINUTES").unwrap_or(fallback.gap_minutes),
            // Zero is a real choice here: never retry.
            retries: env_number("UNI_LOOP_MAX_RETRIES").unwrap_or(fallback.retries),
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

    pub fn exceeded_by(&self, runs: &[AgentRun], now: DateTime<Utc>) -> Option<LoopStop> {
        let iterations = runs.len() as u32;
        if iterations >= self.iterations {
            return Some(LoopStop::IterationCeiling(self.iterations));
        }
        if self.elapsed_minutes(runs, now) >= self.minutes {
            return Some(LoopStop::TimeCeiling(self.minutes));
        }
        let failures = runs.iter().rev().take_while(|run| run.failed).count() as u32;
        if failures > self.retries {
            return Some(LoopStop::FailureCeiling(self.retries));
        }
        None
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AgentRun {
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopStop {
    IterationCeiling(u32),
    TimeCeiling(i64),
    FailureCeiling(u32),
}

impl fmt::Display for LoopStop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IterationCeiling(max) => write!(f, "hit its ceiling of {max} iterations"),
            Self::TimeCeiling(max) => write!(f, "ran past its ceiling of {max} minutes"),
            Self::FailureCeiling(max) => write!(f, "failed more than {max} times in a row"),
        }
    }
}

/// How a self-continuing task is doing, reported each time an iteration ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopOutcome {
    NotLooping,
    Running,
    /// The plan was complete, so the last iteration committed nothing.
    Finished {
        iterations: u32,
    },
    Stopped {
        iterations: u32,
        stop: LoopStop,
    },
}

impl LoopOutcome {
    /// Overnight the completion notification is the only thing that reaches a sleeping human,
    /// so it has to say whether the plan was finished or a ceiling cut it short.
    pub fn headline(&self, workspace: &str) -> Option<String> {
        match self {
            Self::NotLooping | Self::Running => None,
            Self::Finished { iterations } => Some(format!(
                "\u{2705} '{workspace}' finished its plan after {iterations} iterations"
            )),
            Self::Stopped { iterations, stop } => Some(format!(
                "\u{23f9} '{workspace}' stopped after {iterations} iterations: {stop}"
            )),
        }
    }

    pub fn stopped_early(&self) -> bool {
        matches!(self, Self::Stopped { .. })
    }
}

/// One rung of the model ladder: which agent runs the next iteration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopRung {
    pub executor: String,
    pub variant: String,
}

/// The agents a task falls through, in order, as each one is spent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoopLadder {
    rungs: Vec<LoopRung>,
}

impl LoopLadder {
    pub fn from_env() -> Self {
        Self::parse(&env::var("UNI_LOOP_LADDER").unwrap_or_default())
    }

    pub fn parse(spec: &str) -> Self {
        let rungs = spec
            .split(',')
            .filter_map(|entry| {
                let entry = entry.trim();
                if entry.is_empty() {
                    return None;
                }
                let (executor, variant) = entry.split_once('/').unwrap_or((entry, "DEFAULT"));
                Some(LoopRung {
                    executor: executor.trim().to_ascii_uppercase(),
                    variant: variant.trim().to_ascii_uppercase(),
                })
            })
            .collect();
        Self { rungs }
    }

    /// A project may name its own ladder, an environment may name one for everything in it,
    /// and `UNI_LOOP_LADDER` covers the rest. The most specific one that exists wins.
    pub fn for_scope(environment: Option<&str>, project: Option<&str>) -> Self {
        let mut keys = Vec::new();
        if let (Some(environment), Some(project)) = (environment, project) {
            keys.push(ladder_key(&[environment, project]));
        }
        if let Some(environment) = environment {
            keys.push(ladder_key(&[environment]));
        }

        keys.into_iter()
            .filter_map(|key| env::var(key).ok())
            .map(|spec| Self::parse(&spec))
            .find(|ladder| !ladder.is_empty())
            .unwrap_or_else(Self::from_env)
    }

    pub fn is_empty(&self) -> bool {
        self.rungs.is_empty()
    }

    fn position(&self, executor: &str, variant: Option<&str>) -> Option<usize> {
        let executor = executor.to_ascii_uppercase();
        let variant = variant.unwrap_or("DEFAULT").to_ascii_uppercase();
        self.rungs
            .iter()
            .position(|rung| rung.executor == executor && rung.variant == variant)
    }

    /// The agent for the next iteration: the current one while it still has room, the one
    /// below it once it is spent. Wrapping is safe because every move starts a fresh session,
    /// so the first rung comes back with an empty context window.
    pub fn next(&self, executor: &str, variant: Option<&str>, spent: bool) -> Option<&LoopRung> {
        if self.rungs.is_empty() || !spent {
            return None;
        }
        let next = match self.position(executor, variant) {
            Some(current) => (current + 1) % self.rungs.len(),
            None => 0,
        };
        self.rungs.get(next)
    }
}

fn ladder_key(scope: &[&str]) -> String {
    let suffix = scope
        .iter()
        .map(|part| {
            part.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("_");
    format!("UNI_LOOP_LADDER_{suffix}")
}

/// Whether an agent that stopped this full should hand the task to the next one.
pub fn context_is_spent(total_tokens: u32, context_window: u32) -> bool {
    if context_window == 0 {
        return false;
    }
    let percent = positive("UNI_LOOP_CONTEXT_PCT").unwrap_or(DEFAULT_CONTEXT_PERCENT);
    u64::from(total_tokens) * 100 >= u64::from(context_window) * u64::from(percent)
}

/// How stale an interrupted loop may be and still be picked up when the panel restarts.
pub fn resume_within_minutes() -> i64 {
    positive("UNI_LOOP_RESUME_MINUTES").unwrap_or(DEFAULT_RESUME_MINUTES)
}

fn env_number<T: std::str::FromStr>(key: &str) -> Option<T> {
    env::var(key).ok().and_then(|v| v.trim().parse().ok())
}

fn positive<T: std::str::FromStr + PartialOrd + Default>(key: &str) -> Option<T> {
    env_number(key).filter(|v: &T| *v > T::default())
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
    fn the_notification_says_how_the_loop_ended() {
        assert_eq!(LoopOutcome::NotLooping.headline("api"), None);
        assert_eq!(LoopOutcome::Running.headline("api"), None);
        let finished = LoopOutcome::Finished { iterations: 4 };
        assert_eq!(
            finished.headline("api").unwrap(),
            "\u{2705} 'api' finished its plan after 4 iterations"
        );
        let stopped = LoopOutcome::Stopped {
            iterations: 10,
            stop: LoopStop::IterationCeiling(10),
        };
        assert_eq!(
            stopped.headline("api").unwrap(),
            "\u{23f9} 'api' stopped after 10 iterations: hit its ceiling of 10 iterations"
        );
        assert!(stopped.stopped_early());
        assert!(!finished.stopped_early());
    }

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
        let composed = LoopMode::Ralph.compose_prompt(Some("Migrate the ORM"), true);
        assert!(composed.starts_with("Migrate the ORM"));
        assert!(composed.ends_with(&LoopMode::instruction(true)));

        // A continued session already has the task; one handed to another agent does not.
        assert_eq!(
            LoopMode::FollowUp.compose_prompt(Some("Migrate the ORM"), false),
            LoopMode::instruction(false)
        );
        let handed_over = LoopMode::FollowUp.compose_prompt(Some("Migrate the ORM"), true);
        assert!(handed_over.starts_with("Migrate the ORM"));
        assert!(
            handed_over.ends_with(&LoopMode::instruction(true)),
            "an agent with no memory is told to read the repo, not to continue"
        );
        assert_ne!(LoopMode::instruction(true), LoopMode::instruction(false));

        assert_eq!(
            LoopMode::Ralph.compose_prompt(Some("   "), true),
            LoopMode::instruction(true)
        );
        assert_eq!(
            LoopMode::Ralph.compose_prompt(None, true),
            LoopMode::instruction(true)
        );
    }

    #[test]
    fn a_spent_agent_hands_the_task_to_the_next_one() {
        let ladder = LoopLadder::parse("CLAUDE_CODE/POOL_BUILD, CODEX, cursor_agent/default");
        assert!(!ladder.is_empty());

        // Still has room: stay put.
        assert_eq!(
            ladder.next("CLAUDE_CODE", Some("POOL_BUILD"), false),
            None,
            "an agent with room keeps the task"
        );

        let next = ladder
            .next("CLAUDE_CODE", Some("POOL_BUILD"), true)
            .unwrap();
        assert_eq!(next.executor, "CODEX");
        assert_eq!(next.variant, "DEFAULT");

        // Past the last rung it wraps, because every move starts a fresh session.
        let wrapped = ladder.next("CURSOR_AGENT", Some("DEFAULT"), true).unwrap();
        assert_eq!(wrapped.executor, "CLAUDE_CODE");

        // A variant that is not on the ladder enters at the top.
        let entered = ladder
            .next("CLAUDE_CODE", Some("BUILD_LOOP"), true)
            .unwrap();
        assert_eq!(entered.executor, "CLAUDE_CODE");
        assert_eq!(entered.variant, "POOL_BUILD");

        assert_eq!(LoopLadder::parse("  ,  ").next("CODEX", None, true), None);
    }

    #[test]
    fn a_project_or_an_environment_names_its_own_ladder() {
        assert_eq!(ladder_key(&["work"]), "UNI_LOOP_LADDER_WORK");
        assert_eq!(
            ladder_key(&["work", "pdfguru"]),
            "UNI_LOOP_LADDER_WORK_PDFGURU"
        );
        assert_eq!(ladder_key(&["my pets"]), "UNI_LOOP_LADDER_MY_PETS");
    }

    #[test]
    fn a_nearly_full_window_counts_as_spent() {
        // Default ceiling is 80%.
        assert!(context_is_spent(160_000, 200_000));
        assert!(!context_is_spent(159_000, 200_000));
        assert!(
            !context_is_spent(100, 0),
            "an unknown window is not a reason to move"
        );
    }

    fn run(start: i64, end: i64) -> AgentRun {
        AgentRun {
            started_at: at(start),
            completed_at: Some(at(end)),
            failed: false,
        }
    }

    fn at(minutes: i64) -> DateTime<Utc> {
        DateTime::<Utc>::UNIX_EPOCH + chrono::Duration::minutes(minutes)
    }

    #[test]
    fn ceilings_stop_the_loop_and_say_which_one() {
        let limits = LoopLimits {
            iterations: 3,
            minutes: 60,
            retries: 1,
            ..LoopLimits::default()
        };

        assert_eq!(limits.exceeded_by(&[run(0, 5)], at(10)), None);
        assert_eq!(
            limits.exceeded_by(&[run(0, 1), run(2, 3), run(4, 5)], at(10)),
            Some(LoopStop::IterationCeiling(3))
        );
        assert_eq!(
            limits.exceeded_by(&[run(0, 5)], at(60)),
            Some(LoopStop::TimeCeiling(60))
        );
        assert!(LoopStop::TimeCeiling(60).to_string().contains("60 minutes"));
    }

    #[test]
    fn a_crash_is_retried_but_a_broken_loop_is_not() {
        let limits = LoopLimits {
            retries: 1,
            ..LoopLimits::default()
        };
        let failed = |start: i64, end: i64| AgentRun {
            failed: true,
            ..run(start, end)
        };

        // One failure after good work is a hiccup worth retrying.
        assert_eq!(limits.exceeded_by(&[run(0, 5), failed(6, 7)], at(10)), None);
        assert_eq!(
            limits.exceeded_by(&[run(0, 5), failed(6, 7), failed(8, 9)], at(10)),
            Some(LoopStop::FailureCeiling(1))
        );
        // A success in between clears the streak.
        assert_eq!(
            limits.exceeded_by(&[failed(0, 1), run(2, 3), failed(4, 5)], at(10)),
            None
        );
    }

    #[test]
    fn the_clock_restarts_when_a_human_comes_back() {
        let limits = LoopLimits::default();

        let streak = [run(0, 5), run(6, 10), run(11, 15)];
        assert_eq!(limits.elapsed_minutes(&streak, at(20)), 20);

        let resumed = [run(0, 5), run(2000, 2005)];
        assert_eq!(limits.elapsed_minutes(&resumed, at(2010)), 10);

        assert_eq!(limits.elapsed_minutes(&[], at(99)), 0);
    }

    #[test]
    fn only_ralph_starts_fresh() {
        assert!(LoopMode::Ralph.starts_fresh_session());
        assert!(!LoopMode::FollowUp.starts_fresh_session());
        assert!(LoopMode::FollowUp.is_enabled());
        assert!(!LoopMode::Off.is_enabled());
    }
}
