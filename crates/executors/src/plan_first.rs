//! A task is planned before it is implemented, unless it is marked a quick fix.

use std::env;

use crate::{
    actions::{
        ExecutorAction, ExecutorActionType, coding_agent_initial::CodingAgentInitialRequest,
    },
    profile::{ExecutorConfig, ExecutorConfigs},
};

pub const DEFAULT_PLAN_VARIANT: &str = "PLAN";
pub const DEFAULT_PLAN_FILE: &str = "PLAN.md";
/// Typed at the start of a task, so the escape costs one word rather than a settings trip.
pub const DEFAULT_QUICK_MARKER: &str = "quick:";

const DEFAULT_IMPLEMENT_PROMPT: &str = "Work through {file} one box at a time. Do the first unticked box, tick it in {file}, and commit both in one commit. Stop after one box.";

const DEFAULT_PLAN_PROMPT: &str = "Write {file} and commit it. Break the task into the smallest units of work that each end in one commit, as a markdown checklist of `- [ ]` items in the order they must happen. Write no code and change nothing else: the next agent implements this file one box at a time.";

pub fn plan_variant() -> String {
    setting("UNI_PLAN_VARIANT").unwrap_or_else(|| DEFAULT_PLAN_VARIANT.to_string())
}

pub fn plan_file() -> String {
    setting("UNI_PLAN_FILE").unwrap_or_else(|| DEFAULT_PLAN_FILE.to_string())
}

pub fn is_plan_variant(variant: Option<&str>) -> bool {
    variant.is_some_and(|variant| variant.eq_ignore_ascii_case(&plan_variant()))
}

pub fn enabled() -> bool {
    !matches!(
        setting("UNI_PLAN_FIRST").as_deref(),
        Some("0" | "off" | "false" | "no")
    )
}

/// A task the human already knows how to do, which a planning round would only tax.
pub fn is_quick_fix(prompt: &str) -> bool {
    let marker =
        setting("UNI_PLAN_SKIP_MARKER").unwrap_or_else(|| DEFAULT_QUICK_MARKER.to_string());
    prompt
        .trim_start()
        .to_ascii_lowercase()
        .starts_with(&marker.to_ascii_lowercase())
}

fn without_marker(prompt: &str) -> String {
    let marker =
        setting("UNI_PLAN_SKIP_MARKER").unwrap_or_else(|| DEFAULT_QUICK_MARKER.to_string());
    let trimmed = prompt.trim_start();
    match trimmed.get(..marker.len()) {
        Some(head) if head.eq_ignore_ascii_case(&marker) => {
            trimmed[marker.len()..].trim().to_string()
        }
        _ => prompt.to_string(),
    }
}

fn plan_prompt(task: &str) -> String {
    compose(task, "UNI_PLAN_PROMPT", DEFAULT_PLAN_PROMPT)
}

/// The agent that implements a plan is a different one than wrote it, and starts cold.
fn implement_prompt(task: &str) -> String {
    compose(task, "UNI_PLAN_IMPLEMENT_PROMPT", DEFAULT_IMPLEMENT_PROMPT)
}

fn compose(task: &str, key: &str, fallback: &str) -> String {
    let instruction = setting(key)
        .unwrap_or_else(|| fallback.to_string())
        .replace("{file}", &plan_file());
    format!("{task}\n\n---\n\n{instruction}")
}

/// Planning on an agent that has no such variant would run it with whatever `DEFAULT` is,
/// which is not the model the tier was chosen for.
fn has_plan_variant(config: &ExecutorConfig) -> bool {
    ExecutorConfigs::get_cached()
        .executors
        .get(&config.executor)
        .is_some_and(|profile| profile.get_variant(&plan_variant()).is_some())
}

/// The action a task opens with: a planning round whose next action implements the plan, or
/// the implementation alone when planning is off, waived, or unavailable on this agent.
pub fn opening_action(
    prompt: String,
    executor_config: &ExecutorConfig,
    working_dir: Option<String>,
    cleanup_action: Option<ExecutorAction>,
) -> ExecutorAction {
    let build = |prompt: String| {
        ExecutorAction::new(
            ExecutorActionType::CodingAgentInitialRequest(CodingAgentInitialRequest {
                prompt,
                executor_config: executor_config.clone(),
                working_dir: working_dir.clone(),
            }),
            cleanup_action.clone().map(Box::new),
        )
    };

    if is_quick_fix(&prompt) {
        return build(without_marker(&prompt));
    }
    if !enabled() || is_plan_variant(executor_config.variant.as_deref()) {
        return build(prompt);
    }
    if !has_plan_variant(executor_config) {
        tracing::info!(
            "Skipping the planning round: {} has no {} variant",
            executor_config.executor,
            plan_variant()
        );
        return build(prompt);
    }

    let mut planner = executor_config.clone();
    planner.variant = Some(plan_variant());
    // The plan is written by one agent and implemented by another, so these belong to neither.
    planner.model_id = None;
    planner.agent_id = None;
    planner.reasoning_id = None;

    let implement = build(implement_prompt(&prompt));
    ExecutorAction::new(
        ExecutorActionType::CodingAgentInitialRequest(CodingAgentInitialRequest {
            prompt: plan_prompt(&prompt),
            executor_config: planner,
            working_dir: working_dir.clone(),
        }),
        Some(Box::new(implement)),
    )
}

fn setting(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_fix_keeps_its_prompt_and_loses_its_marker() {
        assert!(is_quick_fix("quick: bump the version"));
        assert!(is_quick_fix("  QUICK: bump the version"));
        assert!(!is_quick_fix("rewrite the billing module"));
        assert_eq!(
            without_marker("quick: bump the version"),
            "bump the version"
        );
        assert_eq!(
            without_marker("rewrite the billing module"),
            "rewrite the billing module"
        );
    }

    #[test]
    fn the_planner_is_told_the_task_and_told_not_to_build() {
        let composed = plan_prompt("Add SSO");
        assert!(composed.starts_with("Add SSO"));
        assert!(composed.contains(&plan_file()));
        assert!(composed.contains("Write no code"));
    }

    #[test]
    fn the_implementer_ticks_the_box_it_just_did() {
        let composed = implement_prompt("Add SSO");
        assert!(composed.starts_with("Add SSO"));
        assert!(composed.contains("tick it"));
        assert!(composed.contains(&plan_file()));
    }
}
