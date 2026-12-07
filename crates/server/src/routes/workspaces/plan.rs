use std::path::{Path, PathBuf};

use axum::{Extension, Router, response::Json as ResponseJson, routing::get};
use db::models::workspace::Workspace;
use executors::plan_first;
use serde::Serialize;
use ts_rs::TS;
use utils::response::ApiResponse;

use crate::{DeploymentImpl, error::ApiError};

#[derive(Debug, Serialize, TS)]
pub struct PlanStep {
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Serialize, TS)]
pub struct WorkspacePlan {
    /// Relative to the workspace, so the UI can say which repository the plan belongs to.
    pub path: String,
    pub steps: Vec<PlanStep>,
    pub done: usize,
}

pub(super) fn router() -> Router<DeploymentImpl> {
    Router::new().route("/", get(get_workspace_plan))
}

async fn get_workspace_plan(
    Extension(workspace): Extension<Workspace>,
) -> Result<ResponseJson<ApiResponse<Option<WorkspacePlan>>>, ApiError> {
    let Some(container_ref) = workspace.container_ref.as_deref() else {
        return Ok(ResponseJson(ApiResponse::success(None)));
    };

    let root = PathBuf::from(container_ref);
    let Some(path) = find_plan(&root, &plan_first::plan_file()).await else {
        return Ok(ResponseJson(ApiResponse::success(None)));
    };

    let contents = tokio::fs::read_to_string(&path).await.unwrap_or_default();
    let steps = parse_steps(&contents);
    let done = steps.iter().filter(|step| step.done).count();
    let relative = path
        .strip_prefix(&root)
        .unwrap_or(&path)
        .to_string_lossy()
        .to_string();

    Ok(ResponseJson(ApiResponse::success(Some(WorkspacePlan {
        path: relative,
        steps,
        done,
    }))))
}

/// A workspace holds one directory per repository, so the plan is either at its root or one
/// level down. Deeper than that is somebody's own file, not the plan this panel wrote.
async fn find_plan(root: &Path, file_name: &str) -> Option<PathBuf> {
    let at_root = root.join(file_name);
    if tokio::fs::metadata(&at_root)
        .await
        .is_ok_and(|m| m.is_file())
    {
        return Some(at_root);
    }

    let mut entries = tokio::fs::read_dir(root).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let candidate = entry.path().join(file_name);
        if tokio::fs::metadata(&candidate)
            .await
            .is_ok_and(|m| m.is_file())
        {
            return Some(candidate);
        }
    }
    None
}

fn parse_steps(contents: &str) -> Vec<PlanStep> {
    contents
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let rest = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))?;
            let (marker, text) = rest.split_at_checked(3)?;
            let done = match marker {
                "[ ]" => false,
                "[x]" | "[X]" => true,
                _ => return None,
            };
            Some(PlanStep {
                text: text.trim().to_string(),
                done,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_checklist_lines_become_steps() {
        let steps = parse_steps(
            "# Plan\n\nSome prose.\n- [ ] first thing\n  - [x] second thing\n* [ ] third thing\n- not a step\n",
        );
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].text, "first thing");
        assert!(!steps[0].done);
        assert!(steps[1].done);
        assert_eq!(steps[2].text, "third thing");
    }
}
