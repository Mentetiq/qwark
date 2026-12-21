//! Minimal GitHub REST client used by the "GitHub" commands. The token lives only
//! in the OS credential store and is never included in error messages or output.

use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, Method};
use serde_json::{Value, json};
use thiserror::Error;

use crate::secrets::{ACCOUNT_GITHUB_TOKEN, SecretStore};

#[derive(Debug, Error, Clone)]
pub enum GithubError {
    #[error("GitHub is not connected")]
    NotConfigured,
    #[error("{0}")]
    Http(String),
    #[error("unexpected GitHub response: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct GithubUser {
    pub login: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RepoItem {
    pub full_name: String,
    pub description: Option<String>,
    pub stars: u64,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IssueItem {
    pub title: String,
    pub url: String,
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotificationItem {
    pub title: String,
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreatedIssue {
    pub title: String,
    pub url: String,
    pub number: Option<u64>,
}

#[derive(Clone)]
pub struct GithubClient {
    http: Client,
    base_url: String,
    secrets: Arc<dyn SecretStore>,
}

impl GithubClient {
    pub fn new(http: Client, base_url: String, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            secrets,
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Saved token (not masked). Only for Authorization headers.
    fn token(&self) -> Result<String, GithubError> {
        let keys = self
            .secrets
            .get_keys(ACCOUNT_GITHUB_TOKEN)
            .map_err(|e| GithubError::Http(format!("credential store: {e}")))?;
        keys.into_iter()
            .next()
            .filter(|k| !k.is_empty())
            .ok_or(GithubError::NotConfigured)
    }

    /// Masked token status for the settings API, or `None` when nothing is saved.
    pub fn token_last4(&self) -> Option<String> {
        let keys = self.secrets.get_keys(ACCOUNT_GITHUB_TOKEN).ok()?;
        keys.first().map(|k| {
            let chars: Vec<char> = k.chars().collect();
            if chars.len() <= 4 {
                String::new()
            } else {
                chars[chars.len() - 4..].iter().collect()
            }
        })
    }

    pub fn has_token(&self) -> bool {
        self.token().is_ok()
    }

    async fn send_json(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, GithubError> {
        let token = self.token()?;
        let url = format!("{}{}", self.base_url, path);
        let mut request = self
            .http
            .request(method, url)
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "Qwark-RS")
            .timeout(Duration::from_secs(15));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|e| {
            GithubError::Http(if e.is_timeout() {
                "GitHub timed out".into()
            } else {
                "could not reach GitHub".into()
            })
        })?;
        let status = response.status();
        if !status.is_success() {
            let message = match status.as_u16() {
                401 => "GitHub rejected the token. It may be expired or revoked.".to_string(),
                403 => "GitHub refused the request (rate limit or missing permission).".to_string(),
                404 => "GitHub could not find that item. Check the repository name.".to_string(),
                422 => "GitHub could not accept that request. Check the title and repository."
                    .to_string(),
                other => format!("GitHub answered HTTP {other}."),
            };
            return Err(GithubError::Http(message));
        }
        response
            .json::<Value>()
            .await
            .map_err(|e| GithubError::Parse(e.to_string()))
    }

    pub async fn whoami(&self) -> Result<GithubUser, GithubError> {
        let value = self.send_json(Method::GET, "/user", None).await?;
        let login = value
            .get("login")
            .and_then(Value::as_str)
            .ok_or_else(|| GithubError::Parse("missing login".into()))?;
        Ok(GithubUser {
            login: login.to_string(),
        })
    }

    pub async fn list_repos(&self, limit: usize) -> Result<Vec<RepoItem>, GithubError> {
        let limit = limit.clamp(1, 20);
        let value = self
            .send_json(
                Method::GET,
                &format!(
                    "/user/repos?sort=updated&per_page={limit}&affiliation=owner,collaborator"
                ),
                None,
            )
            .await?;
        parse_repos(&value, limit)
    }

    pub async fn search_repos(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<RepoItem>, GithubError> {
        let limit = limit.clamp(1, 20);
        let path = format!(
            "/search/repositories?q={}&sort=stars&order=desc&per_page={limit}",
            urlencoding::encode(query)
        );
        let value = self.send_json(Method::GET, &path, None).await?;
        let items = value
            .get("items")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        parse_repos(&items, limit)
    }

    pub async fn list_issues(&self, limit: usize) -> Result<Vec<IssueItem>, GithubError> {
        let limit = limit.clamp(1, 20);
        let value = self
            .send_json(
                Method::GET,
                &format!("/issues?filter=assigned&state=open&per_page={}", limit + 10),
                None,
            )
            .await?;
        parse_issues(&value, limit, true)
    }

    pub async fn list_pull_requests(&self, limit: usize) -> Result<Vec<IssueItem>, GithubError> {
        let limit = limit.clamp(1, 20);
        let path = format!("/search/issues?q=is:pr+is:open+author:@me&per_page={limit}");
        let value = self.send_json(Method::GET, &path, None).await?;
        let items = value
            .get("items")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        parse_issues(&items, limit, false)
    }

    pub async fn notifications(&self, limit: usize) -> Result<Vec<NotificationItem>, GithubError> {
        let limit = limit.clamp(1, 20);
        let value = self
            .send_json(
                Method::GET,
                &format!("/notifications?all=false&per_page={limit}"),
                None,
            )
            .await?;
        Ok(parse_notifications(&value, limit))
    }

    pub async fn create_issue(&self, repo: &str, title: &str) -> Result<CreatedIssue, GithubError> {
        let (owner, name) = repo.split_once('/').ok_or_else(|| {
            GithubError::Http("Repository must look like owner/name.".to_string())
        })?;
        if owner.is_empty() || name.is_empty() || name.contains('/') {
            return Err(GithubError::Http(
                "Repository must look like owner/name.".to_string(),
            ));
        }
        let path = format!("/repos/{owner}/{name}/issues");
        let value = self
            .send_json(Method::POST, &path, Some(json!({ "title": title })))
            .await?;
        let url = value
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        Ok(CreatedIssue {
            title: value
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(title)
                .to_string(),
            number: value.get("number").and_then(Value::as_u64),
            url,
        })
    }
}

fn parse_repos(value: &Value, limit: usize) -> Result<Vec<RepoItem>, GithubError> {
    let rows = value
        .as_array()
        .ok_or_else(|| GithubError::Parse("expected a list of repositories".into()))?;
    let mut out = Vec::new();
    for row in rows.iter().take(limit) {
        let Some(full_name) = row.get("full_name").and_then(Value::as_str) else {
            continue;
        };
        out.push(RepoItem {
            full_name: full_name.to_string(),
            description: row
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_string),
            stars: row
                .get("stargazers_count")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            url: row
                .get("html_url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        });
    }
    Ok(out)
}

fn repo_from_url(url: &str) -> Option<String> {
    let after = url.split("/repos/").nth(1)?;
    let parts: Vec<&str> = after.split('/').collect();
    if parts.len() >= 2 {
        Some(format!("{}/{}", parts[0], parts[1]))
    } else {
        None
    }
}

fn parse_issues(
    value: &Value,
    limit: usize,
    skip_prs: bool,
) -> Result<Vec<IssueItem>, GithubError> {
    let rows = value
        .as_array()
        .ok_or_else(|| GithubError::Parse("expected a list of issues".into()))?;
    let mut out = Vec::new();
    for row in rows {
        if out.len() >= limit {
            break;
        }
        if skip_prs && row.get("pull_request").is_some() {
            continue;
        }
        let Some(title) = row.get("title").and_then(Value::as_str) else {
            continue;
        };
        let repo = row
            .get("repository_url")
            .and_then(Value::as_str)
            .and_then(repo_from_url)
            .or_else(|| {
                row.get("repository_url")
                    .and_then(Value::as_str)
                    .and_then(|u| u.rsplit('/').next())
                    .map(str::to_string)
            });
        out.push(IssueItem {
            title: title.to_string(),
            url: row
                .get("html_url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            repo,
        });
    }
    Ok(out)
}

fn parse_notifications(value: &Value, limit: usize) -> Vec<NotificationItem> {
    let mut out = Vec::new();
    if let Some(rows) = value.as_array() {
        for row in rows.iter().take(limit) {
            let Some(title) = row
                .get("subject")
                .and_then(|s| s.get("title"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            out.push(NotificationItem {
                title: title.to_string(),
                repo: row
                    .get("repository")
                    .and_then(|r| r.get("full_name"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_repo_is_extracted_from_api_url() {
        assert_eq!(
            repo_from_url("https://api.github.com/repos/owner/repo").as_deref(),
            Some("owner/repo")
        );
        assert_eq!(repo_from_url("nonsense"), None);
    }

    #[test]
    fn issue_parsing_skips_pull_requests() {
        let value = json!([
            {"title": "Real issue", "html_url": "u1", "repository_url": "https://api.github.com/repos/a/b"},
            {"title": "A PR", "html_url": "u2", "pull_request": {}},
            {"title": "Second issue", "html_url": "u3", "repository_url": "https://api.github.com/repos/c/d"}
        ]);
        let issues = parse_issues(&value, 10, true).unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].title, "Real issue");
        assert_eq!(issues[0].repo.as_deref(), Some("a/b"));
    }

    #[test]
    fn repo_search_items_and_notifications_parse() {
        let repos = parse_repos(
            &json!([{"full_name": "rust-lang/rust", "description": "Rust", "stargazers_count": 100, "html_url": "u"}]),
            5,
        )
        .unwrap();
        assert_eq!(repos[0].full_name, "rust-lang/rust");
        let notes = parse_notifications(
            &json!([{"subject": {"title": "Review requested"}, "repository": {"full_name": "a/b"}}]),
            5,
        );
        assert_eq!(notes[0].title, "Review requested");
        assert_eq!(notes[0].repo.as_deref(), Some("a/b"));
    }
}
