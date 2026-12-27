use super::{Store, V, txt};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const MAX_EDITS: i64 = 128;
const MAX_ROWS: usize = 32;

pub(super) fn init(db: &Connection) {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS profile_edits(
            profile TEXT NOT NULL, seq INTEGER NOT NULL, body BLOB NOT NULL,
            PRIMARY KEY(profile,seq)) WITHOUT ROWID;",
    )
    .expect("HINA-DESK01 Cannot open profile edits");
}

#[derive(Serialize, Deserialize)]
struct Edit {
    tasks: Vec<(usize, V)>,
    pending: Vec<(usize, V)>,
}

fn changed(old: &[V], new: &[V]) -> Option<Vec<(usize, V)>> {
    if new.len() < old.len() || new.len() - old.len() > MAX_ROWS {
        return None;
    }
    let mut changes = vec![];
    for (i, row) in new.iter().enumerate() {
        if old.get(i) != Some(row) {
            if changes.len() == MAX_ROWS {
                return None;
            }
            changes.push((i, row.clone()));
        }
    }
    Some(changes)
}

fn apply(rows: &mut V, patch: Vec<(usize, V)>) -> Option<()> {
    let rows = rows.as_array_mut()?;
    for (i, row) in patch {
        if i == rows.len() {
            rows.push(row);
        } else {
            *rows.get_mut(i)? = row;
        }
    }
    Some(())
}

impl Edit {
    fn between(old: &V, new: &V) -> Option<Self> {
        let old = old.as_object()?;
        let new = new.as_object()?;
        if old.len() != new.len()
            || old.iter().any(|(key, value)| {
                !matches!(key.as_str(), "tasks" | "pending") && new.get(key) != Some(value)
            })
        {
            return None;
        }
        let diff = |key: &str| changed(old.get(key)?.as_array()?, new.get(key)?.as_array()?);
        Some(Self {
            tasks: diff("tasks")?,
            pending: diff("pending")?,
        })
    }
}

// Bind each edit to its profile, exact encrypted base and position in the log.
fn context(id: &str, base: &[u8], seq: i64) -> String {
    format!("hina-edit-v1\0{id}\0{}:{seq}", hex::encode(base))
}

impl Store {
    pub(super) fn checkpoint(&self, id: &str, bytes: &[u8]) -> rusqlite::Result<()> {
        let tx = self.0.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO profiles VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET body=excluded.body",
            params![id, bytes],
        )?;
        tx.execute("DELETE FROM profile_edits WHERE profile=?1", [id])?;
        // Entry zero marks a base written after conversion of old inline subtasks.
        tx.execute(
            "INSERT INTO profile_edits VALUES(?1,0,?2)",
            params![id, &bytes[..12]],
        )?;
        tx.commit()
    }

    pub fn save_edit(&self, old: &V, new: &V) -> bool {
        let id = txt(new, "id");
        let Some(edit) = Edit::between(old, new) else {
            return self.save(new);
        };
        let head = self
            .0
            .query_row(
                "SELECT body, (SELECT max(seq) FROM profile_edits WHERE profile=?1)
             FROM profile_edits WHERE profile=?1 AND seq=0",
                [id],
                |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional();
        let (base, seq) = match head {
            Ok(Some((base, n))) if n < MAX_EDITS => (base, n + 1),
            Ok(_) => return self.save(new),
            Err(_) => return false,
        };
        let body = self.1.0.encrypt(
            &context(id, &base, seq),
            &serde_json::to_vec(&edit).unwrap(),
        );
        self.0
            .execute(
                "INSERT INTO profile_edits VALUES(?1,?2,?3)",
                params![id, seq, body],
            )
            .is_ok()
    }

    pub(super) fn replay(&self, id: &str, base: &[u8], state: &mut V) -> Option<()> {
        let mut stmt = self
            .0
            .prepare("SELECT seq,body FROM profile_edits WHERE profile=?1 ORDER BY seq")
            .ok()?;
        let mut rows = stmt.query([id]).ok()?;
        let mut seq = 0i64;
        while let Some(row) = rows.next().ok()? {
            if row.get::<_, i64>(0).ok()? != seq {
                return None;
            }
            let body = row.get::<_, Vec<u8>>(1).ok()?;
            if seq == 0 {
                if body != base {
                    return None;
                }
            } else {
                let plain = self.1.0.decrypt(&context(id, base, seq), &body)?;
                let edit: Edit = serde_json::from_slice(&plain).ok()?;
                apply(&mut state["tasks"], edit.tasks)?;
                apply(&mut state["pending"], edit.pending)?;
            }
            seq += 1;
        }
        Some(())
    }
}
