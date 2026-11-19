//! Persistence for reading.
use super::*;
/// A consistent copy of the inputs used by the owner's unread-change digest.
pub(crate) struct ChangesSnapshot {
    pub current: Value,
    pub baseline: Option<Value>,
}

fn changes_source(db: &Connection) -> Result<Value> {
    let mut statement = db.prepare(
        "SELECT p.id, p.name, p.status, c.id, c.data, c.owner_basis, f.data
         FROM projects p
         LEFT JOIN cards c ON c.id = (SELECT MAX(id) FROM cards WHERE project_id = p.id)
         LEFT JOIN facts f ON f.project_id = p.id
         WHERE p.removed_at IS NULL ORDER BY p.id",
    )?;
    let projects: Vec<Value> = statement
        .query_map([], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_, String>(0)?, "name": row.get::<_, String>(1)?,
                "status": row.get::<_, String>(2)?,
                "card_version": row.get::<_, Option<i64>>(3)?,
                "card": row.get::<_, Option<String>>(4)?.map(json),
                "owner_basis": row.get::<_, Option<String>>(5)?.map(json),
                "github": crate::facts::github_basis(&row.get::<_, Option<String>>(6)?.map(json).unwrap_or(Value::Null)["github"]),
            }))
        })?
        .collect::<Result<_>>()?;
    let mut statement = db.prepare(
        "SELECT item_id, project_id, title, value, note, item FROM feedback ORDER BY item_id",
    )?;
    let feedback: Vec<Value> = statement
        .query_map([], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_, String>(0)?, "project": row.get::<_, Option<String>>(1)?,
                "title": row.get::<_, String>(2)?, "value": row.get::<_, String>(3)?,
                "note": row.get::<_, String>(4)?,
                "item": row.get::<_, Option<String>>(5)?.map(json),
            }))
        })?
        .collect::<Result<_>>()?;
    Ok(serde_json::json!({"projects": projects, "feedback": feedback}))
}

impl Store {
    /// The current digest inputs and the read baseline they are compared with.
    pub(crate) fn changes_snapshot(&self) -> Result<ChangesSnapshot> {
        self.with(|db| {
            let transaction =
                rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Deferred)?;
            let current = changes_source(&transaction)?;
            let baseline = transaction
                .query_row(
                    "SELECT value FROM prefs WHERE key = 'changes_read'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
                .map(json);
            transaction.commit()?;
            Ok(ChangesSnapshot { current, baseline })
        })
    }

    /// Records what a visit showed (`changes_seen`). A visit that starts a new session
    /// first makes the previous session's last view the read baseline (`changes_read`),
    /// so "new" means new since the owner last looked. Without an earlier view, the
    /// baseline is the current state dated `since`, the previous visit.
    pub(crate) fn visit_changes(&self, at: &str, new_session: bool, since: &str) -> Result<()> {
        self.with(|db| {
            let transaction =
                rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
            let current = changes_source(&transaction)?;
            let pref = |key: &str| -> Result<Option<String>> {
                transaction
                    .query_row("SELECT value FROM prefs WHERE key = ?1", [key], |row| row.get(0))
                    .optional()
            };
            let set = |key: &str, value: &str| -> Result<()> {
                transaction
                    .execute(
                        "INSERT INTO prefs(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                        [key, value],
                    )
                    .map(drop)
            };
            match pref("changes_seen")? {
                Some(seen) if new_session => set("changes_read", &seen)?,
                Some(_) => {}
                None => set(
                    "changes_read",
                    &serde_json::json!({"at": since, "snapshot": current}).to_string(),
                )?,
            }
            set(
                "changes_seen",
                &serde_json::json!({"at": at, "snapshot": current}).to_string(),
            )?;
            transaction.commit()?;
            Ok(())
        })
    }
}
