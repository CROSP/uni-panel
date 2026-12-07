use std::collections::BTreeMap;

use axum::{
    Router,
    extract::State,
    response::Json as ResponseJson,
    routing::{get, post, put},
};
use db::models::{
    repo::{Repo, UpdateRepo},
    scope_config::{ScopeConfig, scope_key},
    workspace::Workspace,
};
use deployment::Deployment;
use executors::{
    policy::{Policy, PolicyOverride},
    profile::ExecutorConfigs,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utils::response::ApiResponse;
use uuid::Uuid;

use crate::{DeploymentImpl, error::ApiError};

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ScopeKind {
    Global,
    Environment,
    Project,
}

#[derive(Debug, Serialize, TS)]
pub struct ScopeRow {
    pub scope: String,
    pub kind: ScopeKind,
    pub environment: Option<String>,
    pub project: Option<String>,
    pub repo_ids: Vec<Uuid>,
    /// What this level decides for itself. Absent means it defers to the level above.
    pub config: Option<PolicyOverride>,
    /// What a task here actually runs under, once the levels above are applied.
    pub resolved: Policy,
    /// Configured, but no repository carries this label any more.
    pub orphaned: bool,
}

#[derive(Debug, Serialize, TS)]
pub struct ScopeRepo {
    pub id: Uuid,
    pub name: String,
    pub display_name: String,
    pub environment: Option<String>,
    pub project: Option<String>,
}

#[derive(Debug, Serialize, TS)]
pub struct AgentOption {
    pub executor: String,
    pub variants: Vec<String>,
    /// False when the agent needs a binary this machine does not have. Putting one on a
    /// ladder would spend an overnight iteration discovering that.
    pub runnable: bool,
}

/// Most agents are fetched with `npx` at run time; these are the ones that are not.
fn needs_binary(executor: &str) -> Option<&'static str> {
    match executor {
        "DROID" => Some("droid"),
        "CURSOR_AGENT" => Some("cursor-agent"),
        _ => None,
    }
}

fn on_path(binary: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(binary).is_file()))
        .unwrap_or(false)
}

#[derive(Debug, Serialize, TS)]
pub struct ScopesView {
    pub scopes: Vec<ScopeRow>,
    pub repos: Vec<ScopeRepo>,
    pub agents: Vec<AgentOption>,
}

#[derive(Debug, Deserialize, TS)]
pub struct SaveScopeConfig {
    pub scope: String,
    pub config: PolicyOverride,
}

#[derive(Debug, Deserialize, TS)]
pub struct DeleteScopeConfig {
    pub scope: String,
}

#[derive(Debug, Deserialize, TS)]
pub struct AssignRepoScope {
    pub repo_id: Uuid,
    pub environment: Option<String>,
    pub project: Option<String>,
}

/// A repository's label is the whole hierarchy, so filing it somewhere is relabelling it.
fn label_for(repo: &Repo, environment: Option<&str>, project: Option<&str>) -> String {
    let leaf = repo
        .display_name
        .rsplit('/')
        .map(str::trim)
        .find(|part| !part.is_empty())
        .unwrap_or(&repo.name)
        .to_string();

    // A repository that is its own project is labelled `environment/repo`, so naming the
    // project after it must not produce `work/api/api`.
    let project = project
        .map(str::trim)
        .filter(|part| !part.is_empty() && !part.eq_ignore_ascii_case(&leaf));

    [
        environment.map(str::trim).filter(|p| !p.is_empty()),
        project,
    ]
    .into_iter()
    .flatten()
    .chain(std::iter::once(leaf.as_str()))
    .collect::<Vec<_>>()
    .join("/")
}

/// A level in the tree before it is answered: where it is and which repositories sit in it.
struct Place {
    environment: Option<String>,
    project: Option<String>,
    repo_ids: Vec<Uuid>,
}

impl Place {
    fn global() -> Self {
        Self::at(None, None)
    }

    fn at(environment: Option<String>, project: Option<String>) -> Self {
        Self {
            environment,
            project,
            repo_ids: Vec::new(),
        }
    }
}

async fn get_scopes(
    State(deployment): State<DeploymentImpl>,
) -> Result<ResponseJson<ApiResponse<ScopesView>>, ApiError> {
    let pool = &deployment.db().pool;
    let repos = Repo::list_all(pool).await?;
    let stored = ScopeConfig::find_all(pool).await?;

    let scope_repos: Vec<ScopeRepo> = repos
        .iter()
        .map(|repo| {
            let (environment, project) = Workspace::repo_env_project(&repo.display_name);
            ScopeRepo {
                id: repo.id,
                name: repo.name.clone(),
                display_name: repo.display_name.clone(),
                environment,
                project,
            }
        })
        .collect();

    // Every level that exists gets a row, with or without a configuration of its own: a level
    // you cannot see is a level you cannot configure.
    let mut places: BTreeMap<String, Place> = BTreeMap::from([(String::new(), Place::global())]);
    for repo in &scope_repos {
        let Some(environment) = repo.environment.clone() else {
            continue;
        };
        places
            .entry(scope_key(Some(&environment), None))
            .or_insert_with(|| Place::at(Some(environment.clone()), None))
            .repo_ids
            .push(repo.id);
        if let Some(project) = repo.project.clone() {
            places
                .entry(scope_key(Some(&environment), Some(&project)))
                .or_insert_with(|| Place::at(Some(environment.clone()), Some(project.clone())))
                .repo_ids
                .push(repo.id);
        }
    }

    let mut orphans: Vec<String> = stored
        .iter()
        .map(|row| row.scope.clone())
        .filter(|scope| !places.contains_key(scope))
        .collect();
    orphans.sort();
    for scope in &orphans {
        let mut parts = scope.splitn(2, '/');
        let environment = parts.next().map(str::to_string);
        let project = parts.next().map(str::to_string);
        places.insert(scope.clone(), Place::at(environment, project));
    }

    let scopes = places
        .into_iter()
        .map(
            |(
                scope,
                Place {
                    environment,
                    project,
                    repo_ids,
                },
            )| ScopeRow {
                kind: match (&environment, &project) {
                    (None, _) => ScopeKind::Global,
                    (Some(_), None) => ScopeKind::Environment,
                    (Some(_), Some(_)) => ScopeKind::Project,
                },
                config: stored
                    .iter()
                    .find(|row| row.scope == scope)
                    .map(|row| row.parsed()),
                resolved: ScopeConfig::resolve_from(
                    &stored,
                    environment.as_deref(),
                    project.as_deref(),
                ),
                orphaned: orphans.contains(&scope),
                scope,
                environment,
                project,
                repo_ids,
            },
        )
        .collect();

    let mut agents: Vec<AgentOption> = ExecutorConfigs::get_cached()
        .executors
        .into_iter()
        .map(|(executor, profile)| {
            let mut variants: Vec<String> = profile.configurations.keys().cloned().collect();
            variants.sort();
            let executor = executor.to_string();
            let runnable = needs_binary(&executor).is_none_or(on_path);
            AgentOption {
                executor,
                variants,
                runnable,
            }
        })
        .collect();
    agents.sort_by(|a, b| a.executor.cmp(&b.executor));

    Ok(ResponseJson(ApiResponse::success(ScopesView {
        scopes,
        repos: scope_repos,
        agents,
    })))
}

async fn save_scope_config(
    State(deployment): State<DeploymentImpl>,
    ResponseJson(payload): ResponseJson<SaveScopeConfig>,
) -> Result<ResponseJson<ApiResponse<()>>, ApiError> {
    let pool = &deployment.db().pool;
    if payload.config.is_empty() {
        ScopeConfig::delete(pool, &payload.scope).await?;
    } else {
        ScopeConfig::upsert(pool, &payload.scope, &payload.config).await?;
    }
    Ok(ResponseJson(ApiResponse::success(())))
}

async fn delete_scope_config(
    State(deployment): State<DeploymentImpl>,
    ResponseJson(payload): ResponseJson<DeleteScopeConfig>,
) -> Result<ResponseJson<ApiResponse<()>>, ApiError> {
    ScopeConfig::delete(&deployment.db().pool, &payload.scope).await?;
    Ok(ResponseJson(ApiResponse::success(())))
}

async fn assign_repo_scope(
    State(deployment): State<DeploymentImpl>,
    ResponseJson(payload): ResponseJson<AssignRepoScope>,
) -> Result<ResponseJson<ApiResponse<Repo>>, ApiError> {
    let pool = &deployment.db().pool;
    let repo = Repo::find_by_id(pool, payload.repo_id)
        .await?
        .ok_or(db::models::repo::RepoError::NotFound)?;

    let display_name = label_for(
        &repo,
        payload.environment.as_deref(),
        payload.project.as_deref(),
    );
    let before = Workspace::repo_env_project(&repo.display_name);
    let updated = Repo::update(
        pool,
        repo.id,
        &UpdateRepo {
            display_name: Some(Some(display_name)),
            ..Default::default()
        },
    )
    .await?;

    carry_config(
        pool,
        &before,
        &Workspace::repo_env_project(&updated.display_name),
    )
    .await?;

    Ok(ResponseJson(ApiResponse::success(updated)))
}

/// Moving the last repository out of a scope is how a scope gets renamed. Leaving its
/// settings behind would silently run the renamed scope under different ones.
async fn carry_config(
    pool: &sqlx::SqlitePool,
    before: &(Option<String>, Option<String>),
    after: &(Option<String>, Option<String>),
) -> Result<(), ApiError> {
    let from = scope_key(before.0.as_deref(), before.1.as_deref());
    let to = scope_key(after.0.as_deref(), after.1.as_deref());
    if from.is_empty() || from == to {
        return Ok(());
    }

    let stored = ScopeConfig::find_all(pool).await?;
    let Some(config) = stored.iter().find(|row| row.scope == from) else {
        return Ok(());
    };
    if stored.iter().any(|row| row.scope == to) {
        return Ok(());
    }

    let still_occupied = Repo::list_all(pool).await?.iter().any(|repo| {
        let (environment, project) = Workspace::repo_env_project(&repo.display_name);
        scope_key(environment.as_deref(), project.as_deref()) == from
    });
    if still_occupied {
        return Ok(());
    }

    ScopeConfig::upsert(pool, &to, &config.parsed()).await?;
    ScopeConfig::delete(pool, &from).await?;
    tracing::info!("Scope '{from}' was renamed to '{to}', its settings moved with it");
    Ok(())
}

pub fn router() -> Router<DeploymentImpl> {
    Router::new()
        .route("/scopes", get(get_scopes))
        .route("/scopes/config", put(save_scope_config))
        .route("/scopes/config/delete", post(delete_scope_config))
        .route("/scopes/assign", post(assign_repo_scope))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(display_name: &str) -> Repo {
        Repo {
            id: Uuid::nil(),
            path: std::path::PathBuf::new(),
            name: display_name
                .rsplit('/')
                .next()
                .unwrap_or("repo")
                .to_string(),
            display_name: display_name.to_string(),
            setup_script: None,
            cleanup_script: None,
            archive_script: None,
            copy_files: None,
            parallel_setup_script: false,
            dev_server_script: None,
            default_target_branch: None,
            default_working_dir: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn filing_a_repository_rewrites_its_label_and_keeps_its_own_name() {
        let api = repo("work/pdfguru/api");
        assert_eq!(
            label_for(&api, Some("personal"), Some("side")),
            "personal/side/api"
        );
        assert_eq!(label_for(&api, Some("personal"), None), "personal/api");
        assert_eq!(label_for(&api, None, None), "api");
    }

    #[test]
    fn a_repository_that_is_its_own_project_is_not_named_twice() {
        let drecrm = repo("personal/DreCRM");
        assert_eq!(
            label_for(&drecrm, Some("personal"), Some("DreCRM")),
            "personal/DreCRM"
        );
        assert_eq!(
            label_for(&drecrm, Some("personal"), Some("drecrm")),
            "personal/DreCRM"
        );
    }
}
