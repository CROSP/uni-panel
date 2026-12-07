use axum::{Router, response::Json as ResponseJson, routing::get};
use serde::Serialize;
use ts_rs::TS;
use utils::response::ApiResponse;

use crate::{DeploymentImpl, error::ApiError};

#[derive(Debug, Serialize, TS)]
pub struct PoolAccount {
    pub name: String,
    pub active: bool,
    /// Never used yet, so the proxy has no number to report.
    pub session_percent: Option<f32>,
    pub weekly_percent: Option<f32>,
}

#[derive(Debug, Serialize, TS)]
pub struct PoolStatus {
    /// False when there is no account pool on this machine at all.
    pub configured: bool,
    pub active: Option<String>,
    pub switch_at: Option<f32>,
    /// Accounts still under the switch threshold on both windows.
    pub spare: usize,
    pub accounts: Vec<PoolAccount>,
}

impl PoolStatus {
    fn absent() -> Self {
        Self {
            configured: false,
            active: None,
            switch_at: None,
            spare: 0,
            accounts: Vec::new(),
        }
    }
}

fn percent_after(line: &str, label: &str) -> Option<f32> {
    line.split_once(label)?
        .1
        .trim_start()
        .split('%')
        .next()?
        .trim()
        .parse()
        .ok()
}

/// `teamclaude status` is the only interface the proxy offers; there is no JSON form and no
/// HTTP endpoint, so its printed report is what gets read.
fn parse(report: &str) -> PoolStatus {
    let mut status = PoolStatus {
        configured: true,
        ..PoolStatus::absent()
    };
    status.configured = true;

    for line in report.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix("Active account:") {
            status.active = Some(name.trim().to_string());
        } else if trimmed.starts_with("Switch at:") {
            status.switch_at = percent_after(trimmed, "Switch at:");
        } else if let Some(name) = trimmed.strip_suffix("(oauth)").or(trimmed
            .strip_suffix("(oauth) *")
            .or(trimmed.strip_suffix("(api)")))
        {
            status.accounts.push(PoolAccount {
                name: name.trim().to_string(),
                active: trimmed.ends_with('*'),
                session_percent: None,
                weekly_percent: None,
            });
        } else if trimmed.starts_with("Session:")
            && let Some(account) = status.accounts.last_mut()
        {
            account.session_percent = percent_after(trimmed, "Session:");
            account.weekly_percent = percent_after(trimmed, "Weekly:");
        }
    }

    let ceiling = status.switch_at.unwrap_or(95.0);
    // An account the proxy has no numbers for has not been used, which is headroom.
    status.spare = status
        .accounts
        .iter()
        .filter(|account| {
            account.session_percent.unwrap_or(0.0) < ceiling
                && account.weekly_percent.unwrap_or(0.0) < ceiling
        })
        .count();
    status
}

async fn get_pool() -> Result<ResponseJson<ApiResponse<PoolStatus>>, ApiError> {
    let output = tokio::process::Command::new("teamclaude")
        .arg("status")
        .output()
        .await;

    let status = match output {
        Ok(output) if output.status.success() => parse(&String::from_utf8_lossy(&output.stdout)),
        _ => PoolStatus::absent(),
    };
    Ok(ResponseJson(ApiResponse::success(status)))
}

pub fn router() -> Router<DeploymentImpl> {
    Router::new().route("/pool", get(get_pool))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "Active account: d@example.com\nSwitch at:      95% usage\n\n  a@example.com (oauth)\n    Status:   active\n    Session:  95.0% used    Weekly: 52.0% used\n    Total:    499327 tokens, 204 requests\n\n  d@example.com (oauth) *\n    Status:   active\n    Session:  36.0% used    Weekly: 5.0% used\n\n  fresh@example.com (oauth)\n    Status:   active\n    Tokens:   - used    Requests: - used\n";

    #[test]
    fn the_report_names_the_active_account_and_what_is_left() {
        let status = parse(REPORT);
        assert_eq!(status.active.as_deref(), Some("d@example.com"));
        assert_eq!(status.switch_at, Some(95.0));
        assert_eq!(status.accounts.len(), 3);
        assert_eq!(status.accounts[0].session_percent, Some(95.0));
        assert_eq!(status.accounts[0].weekly_percent, Some(52.0));
        assert!(status.accounts[1].active);
    }

    #[test]
    fn a_spent_account_is_not_counted_as_headroom() {
        // The first is at the threshold; the active one and the unused one are not.
        assert_eq!(parse(REPORT).spare, 2);
    }

    #[test]
    fn no_pool_on_this_machine_is_not_an_error() {
        assert!(!PoolStatus::absent().configured);
    }
}
