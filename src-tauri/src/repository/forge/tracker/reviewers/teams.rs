//! Team reviewer mapping adapted from T3's gitHubPullRequestJson.ts and
//! GitHubPullRequestApi.ts. Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
use super::*;
use std::collections::HashSet;

impl Person {
    // Ordinary logins cannot contain a slash. User and team IDs occupy
    // independent namespaces, even when their integer values coincide.
    pub(super) fn is_team(&self) -> bool {
        self.login.contains('/')
    }

    pub(super) fn same_reviewer(&self, other: &Self) -> bool {
        self.is_team() == other.is_team()
            && (self.id == other.id || self.login.eq_ignore_ascii_case(&other.login))
    }
}

impl Provider {
    fn owner(&self) -> Result<&str, &'static str> {
        if self.gitlab {
            return Err(CHANGED);
        }
        self.repo
            .strip_prefix("repos/")
            .and_then(|path| path.split_once('/'))
            .map(|(owner, _)| owner)
            .filter(|s| {
                (1..=39).contains(&s.len())
                    && !s.starts_with('-')
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .ok_or(CHANGED)
    }

    fn slug<'a>(&self, team: &'a Person) -> Result<&'a str, &'static str> {
        let (owner, slug) = team.login.split_once('/').ok_or(CHANGED)?;
        if owner != self.owner()?
            || !(1..=100).contains(&slug.len())
            || slug.starts_with(['-', '.'])
            || !slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        {
            return Err(CHANGED);
        }
        Ok(slug)
    }

    pub(super) fn team_field(&self, person: &Person) -> Result<String, &'static str> {
        Ok(format!("team_reviewers[]={}", self.slug(person)?))
    }

    pub(super) fn teams(&self, value: &Value) -> Result<Vec<Person>, &'static str> {
        let rows = value.as_array().ok_or(CHANGED)?;
        let mut ids = HashSet::new();
        let mut slugs = HashSet::new();
        rows.iter()
            .map(|row| {
                let owner = self.owner()?;
                if let Some(org) = row.get("organization") {
                    if !org["login"]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case(owner))
                    {
                        return Err(CHANGED);
                    }
                }
                let slug = row["slug"].as_str().ok_or(CHANGED)?;
                let team = Person {
                    id: id(row)?,
                    login: format!("{owner}/{slug}"),
                };
                self.slug(&team)?;
                if !ids.insert(team.id) || !slugs.insert(slug.to_ascii_lowercase()) {
                    return Err(CHANGED);
                }
                Ok(team)
            })
            .collect()
    }

    pub(super) async fn team_page(
        &self,
        cwd: &Path,
        page: u32,
    ) -> Result<Vec<Person>, &'static str> {
        self.owner()?;
        valid_page(page)?;
        let path = format!("{}/teams?per_page={PER_PAGE}&page={page}", self.repo);
        let teams = self.teams(&self.read(cwd, &path).await?)?;
        if teams.len() > PER_PAGE {
            return Err(CHANGED);
        }
        Ok(teams)
    }
}

impl Reviewers {
    pub(super) fn add_teams(&mut self, page: u32, teams: Result<Vec<Person>, &'static str>) {
        self.teams_available = Some(teams.is_ok());
        if let Ok(teams) = teams {
            self.has_more |= page < MAX_PAGE && teams.len() >= PER_PAGE;
            self.candidates.extend(
                teams
                    .into_iter()
                    .filter(|team| !self.requested.iter().any(|r| r.same_reviewer(team))),
            );
        }
    }
}
