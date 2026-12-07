use chrono::{DateTime, Utc};
use executors::policy::{Policy, PolicyOverride};
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};
use ts_rs::TS;

#[derive(Debug, Clone, FromRow, Serialize, TS)]
pub struct ScopeConfig {
    /// `''` for everything, `work` for an environment, `work/pdfguru` for a project.
    pub scope: String,
    pub settings: String,
    #[ts(type = "Date")]
    pub created_at: DateTime<Utc>,
    #[ts(type = "Date")]
    pub updated_at: DateTime<Utc>,
}

/// Scopes are named by a repository's label, which a human types, so two spellings of the
/// same name must not become two configurations.
pub fn normalize(part: &str) -> String {
    part.trim().to_ascii_lowercase()
}

pub fn scope_key(environment: Option<&str>, project: Option<&str>) -> String {
    match (environment, project) {
        (Some(environment), Some(project)) => {
            format!("{}/{}", normalize(environment), normalize(project))
        }
        (Some(environment), None) => normalize(environment),
        _ => String::new(),
    }
}

/// The scopes a task sits in, general first, so the most specific one is applied last.
pub fn scope_chain(environment: Option<&str>, project: Option<&str>) -> Vec<String> {
    let mut chain = vec![String::new()];
    if let Some(environment) = environment.filter(|e| !e.trim().is_empty()) {
        chain.push(scope_key(Some(environment), None));
        if let Some(project) = project.filter(|p| !p.trim().is_empty()) {
            chain.push(scope_key(Some(environment), Some(project)));
        }
    }
    chain
}

impl ScopeConfig {
    /// An unreadable row is a configuration that was hand-edited into nonsense. Ignoring it
    /// silently would run the task under settings nobody chose, so it is logged and dropped.
    pub fn parsed(&self) -> PolicyOverride {
        serde_json::from_str(&self.settings).unwrap_or_else(|e| {
            tracing::error!(
                "Scope '{}' has unreadable settings, ignoring: {e}",
                self.scope
            );
            PolicyOverride::default()
        })
    }

    pub async fn find_all(pool: &SqlitePool) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as!(
            Self,
            r#"SELECT scope AS "scope!: String",
                      settings AS "settings!: String",
                      created_at AS "created_at!: DateTime<Utc>",
                      updated_at AS "updated_at!: DateTime<Utc>"
               FROM scope_configs ORDER BY scope"#
        )
        .fetch_all(pool)
        .await
    }

    pub async fn upsert(
        pool: &SqlitePool,
        scope: &str,
        settings: &PolicyOverride,
    ) -> Result<(), sqlx::Error> {
        let encoded = serde_json::to_string(settings).unwrap_or_else(|_| "{}".to_string());
        sqlx::query!(
            r#"INSERT INTO scope_configs (scope, settings) VALUES ($1, $2)
               ON CONFLICT(scope) DO UPDATE
               SET settings = excluded.settings, updated_at = CURRENT_TIMESTAMP"#,
            scope,
            encoded
        )
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn delete(pool: &SqlitePool, scope: &str) -> Result<(), sqlx::Error> {
        sqlx::query!("DELETE FROM scope_configs WHERE scope = $1", scope)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn resolve(
        pool: &SqlitePool,
        environment: Option<&str>,
        project: Option<&str>,
    ) -> Result<Policy, sqlx::Error> {
        let stored = Self::find_all(pool).await?;
        Ok(Self::resolve_from(&stored, environment, project))
    }

    pub fn resolve_from(
        stored: &[Self],
        environment: Option<&str>,
        project: Option<&str>,
    ) -> Policy {
        let overrides: Vec<_> = scope_chain(environment, project)
            .into_iter()
            .filter_map(|scope| stored.iter().find(|row| row.scope == scope))
            .map(|row| row.parsed())
            .collect();
        Policy::resolved(overrides.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_is_named_the_same_however_the_label_was_typed() {
        assert_eq!(scope_key(Some(" Work "), Some("PdfGuru")), "work/pdfguru");
        assert_eq!(scope_key(Some("work"), None), "work");
        assert_eq!(scope_key(None, Some("pdfguru")), "");
    }

    #[test]
    fn an_unfiled_repository_is_configured_only_by_the_global_scope() {
        assert_eq!(scope_chain(None, None), vec![""]);
        assert_eq!(scope_chain(Some("work"), None), vec!["", "work"]);
        assert_eq!(
            scope_chain(Some("work"), Some("pdfguru")),
            vec!["", "work", "work/pdfguru"]
        );
    }
}
