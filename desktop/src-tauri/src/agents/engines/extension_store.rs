//! What the person added to their extensions, kept in the local database.

use super::*;
pub(crate) use misty_agents::starts::extension_repos::extension_store::*;

pub(super) fn load_managed_skill_by_id(
    store: &Store,
    account: &str,
    skill_id: &str,
) -> Result<Option<ManagedSkillRecord>, String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    conn.query_row(
        "SELECT skill_id, slug, name, description, content, source_kind, source_ref,
                file_path, sha256, locally_edited, updated_at
         FROM managed_skills
         WHERE account = ?1 AND skill_id = ?2",
        params![account, skill_id],
        |row| {
            Ok(ManagedSkillRecord {
                skill_id: row.get(0)?,
                slug: row.get(1)?,
                name: row.get(2)?,
                description: row.get(3)?,
                content: row.get(4)?,
                source_kind: row.get(5)?,
                source_ref: row.get(6)?,
                file_path: row.get(7)?,
                sha256: row.get(8)?,
                locally_edited: row.get::<_, i64>(9)? != 0,
                updated_at: row.get(10)?,
            })
        },
    )
    .optional()
    .map_err(db_err)
}

pub(super) fn upsert_managed_skill(
    store: &Store,
    account: &str,
    record: &ManagedSkillRecord,
) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    conn.execute(
        "INSERT INTO managed_skills
            (account, skill_id, slug, name, description, content, source_kind, source_ref,
             file_path, sha256, locally_edited, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(account, skill_id) DO UPDATE SET
            slug = excluded.slug,
            name = excluded.name,
            description = excluded.description,
            content = excluded.content,
            source_kind = excluded.source_kind,
            source_ref = excluded.source_ref,
            file_path = excluded.file_path,
            sha256 = excluded.sha256,
            locally_edited = excluded.locally_edited,
            updated_at = excluded.updated_at",
        params![
            account,
            record.skill_id,
            record.slug,
            record.name,
            record.description,
            record.content,
            record.source_kind,
            record.source_ref,
            record.file_path,
            record.sha256,
            if record.locally_edited { 1i64 } else { 0i64 },
            record.updated_at,
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

pub(super) fn delete_managed_skill_row(
    store: &Store,
    account: &str,
    skill_id: &str,
) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    conn.execute(
        "DELETE FROM managed_skills WHERE account = ?1 AND skill_id = ?2",
        params![account, skill_id],
    )
    .map_err(db_err)?;
    conn.execute(
        "DELETE FROM extension_installs WHERE account = ?1 AND extension_id = ?2",
        params![account, skill_id],
    )
    .map_err(db_err)?;
    Ok(())
}

pub(super) fn sync_snapshot(store: &Store, account: &str) {
    if let Ok(state) = load_state(store, account) {
        skills_ops::sync_shared_snapshot(account, &state);
    }
}

pub(super) fn save_repo_row(
    store: &Store,
    account: &str,
    repo_url: &str,
    commit_sha: &str,
    digest_sha256: &str,
    payload: &serde_json::Value,
) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    let payload_json = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO extension_repos (account, repo_url, commit_sha, digest_sha256, payload_json, fetched_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(account, repo_url) DO UPDATE SET
           commit_sha = excluded.commit_sha,
           digest_sha256 = excluded.digest_sha256,
           payload_json = excluded.payload_json,
           fetched_at = excluded.fetched_at",
        params![account, repo_url, commit_sha, digest_sha256, payload_json, now_ms()],
    )
    .map_err(db_err)?;
    Ok(())
}

pub(super) fn remove_repo_row(store: &Store, account: &str, repo_url: &str) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    conn.execute(
        "DELETE FROM extension_repos WHERE account = ?1 AND repo_url = ?2",
        params![account, repo_url],
    )
    .map_err(db_err)?;
    Ok(())
}

pub(super) fn save_install_row(
    store: &Store,
    account: &str,
    extension_id: &str,
    installed: bool,
    engines: &[String],
    bots: &[String],
) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    let engines_json = serde_json::to_string(engines).map_err(|e| e.to_string())?;
    let bots_json = serde_json::to_string(bots).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO extension_installs (account, extension_id, installed, engines_json, bots_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(account, extension_id) DO UPDATE SET
           installed = excluded.installed,
           engines_json = excluded.engines_json,
           bots_json = excluded.bots_json,
           updated_at = excluded.updated_at",
        params![
            account,
            extension_id,
            if installed { 1i64 } else { 0i64 },
            engines_json,
            bots_json,
            now_ms()
        ],
    )
    .map_err(db_err)?;
    Ok(())
}
