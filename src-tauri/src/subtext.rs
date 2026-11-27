use rusqlite::{params, Connection};
use serde::Serialize;
use std::sync::Mutex;
use tauri::State;

pub struct SubtextDb(pub Mutex<Connection>);

pub fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS subtext (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            doc_key TEXT NOT NULL,
            kind TEXT NOT NULL,
            page INTEGER NOT NULL,
            seconds INTEGER,
            body TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS subtext_doc ON subtext(doc_key);
        CREATE TABLE IF NOT EXISTS highlights (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            doc_key TEXT NOT NULL,
            page INTEGER NOT NULL,
            rects TEXT NOT NULL,
            color TEXT NOT NULL,
            text TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS highlights_doc ON highlights(doc_key);",
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    id: i64,
    kind: String,
    /// 1-based page number
    page: i64,
    seconds: Option<i64>,
    body: String,
}

#[tauri::command]
pub fn subtext_list(doc_key: String, db: State<'_, SubtextDb>) -> Result<Vec<Entry>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, page, seconds, body FROM subtext
             WHERE doc_key = ?1
             ORDER BY (seconds IS NULL), seconds, id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![doc_key], |r| {
            Ok(Entry {
                id: r.get(0)?,
                kind: r.get(1)?,
                page: r.get(2)?,
                seconds: r.get(3)?,
                body: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let out = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string());
    out
}

#[tauri::command]
pub fn subtext_add(
    doc_key: String,
    kind: String,
    page: i64,
    seconds: Option<i64>,
    body: String,
    db: State<'_, SubtextDb>,
) -> Result<(), String> {
    if kind != "transcript" && kind != "note" {
        return Err("unknown entry kind".into());
    }
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("entry is empty".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO subtext (doc_key, kind, page, seconds, body) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![doc_key, kind, page, seconds, body],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn subtext_delete(id: i64, db: State<'_, SubtextDb>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM subtext WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// SHA-256 of the file's contents, computed off the UI thread.
#[tauri::command]
pub async fn file_fingerprint(path: String) -> Result<String, String> {
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        use sha2::{Digest, Sha256};
        use std::io::Read;
        let t0 = std::time::Instant::now();
        let mut file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = file.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        eprintln!("[fingerprint] {:?} hashed in {:?}", path, t0.elapsed());
               let digest = hasher.finalize();
        let bytes: &[u8] = digest.as_ref();
        Ok(format!(
            "sha256:{}",
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ))
    })
    .await
    .map_err(|e| e.to_string())?;
    result
}

/// One-time migration: entries saved under the file's path move to its content fingerprint.
#[tauri::command]
pub fn subtext_adopt(
    path: String,
    fingerprint: String,
    db: State<'_, SubtextDb>,
) -> Result<u64, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let n = conn
        .execute(
            "UPDATE subtext SET doc_key = ?1 WHERE doc_key = ?2",
            params![fingerprint, path],
        )
        .map_err(|e| e.to_string())?;
    if n > 0 {
        eprintln!("[subtext] adopted {n} entries for {path:?}");
    }
    Ok(n as u64)
}
#[tauri::command]
pub fn subtext_update(
    id: i64,
    page: i64,
    seconds: Option<i64>,
    body: String,
    db: State<'_, SubtextDb>,
) -> Result<(), String> {
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("entry is empty".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let changed = conn
        .execute(
            "UPDATE subtext SET page = ?1, seconds = ?2, body = ?3 WHERE id = ?4",
            params![page, seconds, body, id],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("entry no longer exists".into());
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Highlight {
    id: i64,
    /// 0-based page index
    page: i64,
    /// [left, top, width, height] in PDF points from the page's top-left corner
    rects: Vec<[f32; 4]>,
    color: String,
    text: String,
}

#[tauri::command]
pub fn highlight_list(
    doc_key: String,
    db: State<'_, SubtextDb>,
) -> Result<Vec<Highlight>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, page, rects, color, text FROM highlights WHERE doc_key = ?1 ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![doc_key], |r| {
            let rects_json: String = r.get(2)?;
            Ok(Highlight {
                id: r.get(0)?,
                page: r.get(1)?,
                rects: serde_json::from_str(&rects_json).unwrap_or_default(),
                color: r.get(3)?,
                text: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let out = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string());
    out
}

#[tauri::command]
pub fn highlight_add(
    doc_key: String,
    page: i64,
    rects: Vec<[f32; 4]>,
    color: String,
    text: String,
    db: State<'_, SubtextDb>,
) -> Result<(), String> {
    if rects.is_empty() {
        return Err("nothing selected".into());
    }
    if color.len() > 20 {
        return Err("bad colour".into());
    }
    let rects_json = serde_json::to_string(&rects).map_err(|e| e.to_string())?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO highlights (doc_key, page, rects, color, text) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![doc_key, page, rects_json, color, text],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn highlight_delete(id: i64, db: State<'_, SubtextDb>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM highlights WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

use rusqlite::OptionalExtension;

fn ensure_session_table(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS session (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        [],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// The saved session as a JSON string, if there is one.
#[tauri::command]
pub fn session_load(db: State<'_, SubtextDb>) -> Result<Option<String>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_session_table(&conn)?;
    conn.query_row("SELECT value FROM session WHERE key = 'main'", [], |r| {
        r.get::<_, String>(0)
    })
    .optional()
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn session_save(value: String, db: State<'_, SubtextDb>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_session_table(&conn)?;
    conn.execute(
        "INSERT INTO session (key, value) VALUES ('main', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(serde::Deserialize)]
pub struct NewEntry {
    kind: String,
    page: i64,
    seconds: Option<i64>,
    body: String,
}

/// Adds many entries in one transaction (used by transcript import).
#[tauri::command]
pub fn subtext_add_many(
    doc_key: String,
    items: Vec<NewEntry>,
    db: State<'_, SubtextDb>,
) -> Result<usize, String> {
    if items.len() > 5000 {
        return Err("too many entries (max 5000)".into());
    }
    let mut conn = db.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut added = 0usize;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO subtext (doc_key, kind, page, seconds, body) VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .map_err(|e| e.to_string())?;
        for item in items {
            if item.kind != "transcript" && item.kind != "note" {
                continue;
            }
            let body = item.body.trim();
            if body.is_empty() {
                continue;
            }
            stmt.execute(params![doc_key, item.kind, item.page, item.seconds, body])
                .map_err(|e| e.to_string())?;
            added += 1;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(added)
}

/// Reads a small text file (UTF-8, or UTF-16 with a byte-order mark).
#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 5 * 1024 * 1024 {
        return Err("file is larger than 5 MB".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes[..]);
        String::from_utf8_lossy(body).into_owned()
    };
    Ok(text)
}

/// Moves this transcript entry, and the following entries (in time order) that share its
/// current page, to `new_page`. Returns how many entries moved.
#[tauri::command]
pub fn subtext_pin_page(
    doc_key: String,
    id: i64,
    new_page: i64,
    db: State<'_, SubtextDb>,
) -> Result<usize, String> {
    if new_page < 1 {
        return Err("bad page number".into());
    }
    let mut conn = db.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let rows: Vec<(i64, i64)> = {
        let mut stmt = tx
            .prepare(
                "SELECT id, page FROM subtext
                 WHERE doc_key = ?1 AND kind = 'transcript'
                 ORDER BY (seconds IS NULL), seconds, id",
            )
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map(params![doc_key], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| e.to_string())?;
        mapped.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
    };
    let start = rows
        .iter()
        .position(|(row_id, _)| *row_id == id)
        .ok_or("entry not found")?;
    let old_page = rows[start].1;
    let mut moved = 0usize;
    for (row_id, page) in rows.iter().skip(start) {
        if *page != old_page {
            break;
        }
        tx.execute(
            "UPDATE subtext SET page = ?1 WHERE id = ?2",
            params![new_page, row_id],
        )
        .map_err(|e| e.to_string())?;
        moved += 1;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(moved)
}

/// (page index, rectangles, colour name) for every stored highlight of a document.
pub fn highlights_for(
    db: &SubtextDb,
    doc_key: &str,
) -> Result<Vec<(i64, Vec<[f32; 4]>, String)>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT page, rects, color FROM highlights WHERE doc_key = ?1 ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![doc_key], |r| {
            let json: String = r.get(1)?;
            Ok((
                r.get::<_, i64>(0)?,
                serde_json::from_str::<Vec<[f32; 4]>>(&json).unwrap_or_default(),
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let out = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string());
    out
}
fn ensure_recent_table(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS recent (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL UNIQUE
        )",
        [],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// The 10 most recently opened files, newest first.
#[tauri::command]
pub fn recent_list(db: State<'_, SubtextDb>) -> Result<Vec<String>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_recent_table(&conn)?;
    let mut stmt = conn
        .prepare("SELECT path FROM recent ORDER BY id DESC LIMIT 10")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let out = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string());
    out
}

#[tauri::command]
pub fn recent_add(path: String, db: State<'_, SubtextDb>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_recent_table(&conn)?;
    conn.execute("DELETE FROM recent WHERE path = ?1", params![path])
        .map_err(|e| e.to_string())?;
    conn.execute("INSERT INTO recent (path) VALUES (?1)", params![path])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM recent WHERE id NOT IN (SELECT id FROM recent ORDER BY id DESC LIMIT 20)",
        [],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn recent_remove(path: String, db: State<'_, SubtextDb>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_recent_table(&conn)?;
    conn.execute("DELETE FROM recent WHERE path = ?1", params![path])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn recent_clear(db: State<'_, SubtextDb>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_recent_table(&conn)?;
    conn.execute("DELETE FROM recent", []).map_err(|e| e.to_string())?;
    Ok(())
}

fn ensure_pins_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS pins (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            doc_key TEXT NOT NULL,
            page INTEGER NOT NULL,
            x REAL NOT NULL,
            y REAL NOT NULL,
            body TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS pins_doc ON pins(doc_key);",
    )
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Pin {
    id: i64,
    /// 0-based page index
    page: i64,
    /// position in PDF points from the page's top-left corner
    x: f64,
    y: f64,
    body: String,
}

#[tauri::command]
pub fn pin_list(doc_key: String, db: State<'_, SubtextDb>) -> Result<Vec<Pin>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_pins_table(&conn)?;
    let mut stmt = conn
        .prepare("SELECT id, page, x, y, body FROM pins WHERE doc_key = ?1 ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![doc_key], |r| {
            Ok(Pin {
                id: r.get(0)?,
                page: r.get(1)?,
                x: r.get(2)?,
                y: r.get(3)?,
                body: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let out = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string());
    out
}

#[tauri::command]
pub fn pin_add(
    doc_key: String,
    page: i64,
    x: f64,
    y: f64,
    body: String,
    db: State<'_, SubtextDb>,
) -> Result<(), String> {
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("note is empty".into());
    }
    if body.len() > 20_000 {
        return Err("note is too long".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_pins_table(&conn)?;
    conn.execute(
        "INSERT INTO pins (doc_key, page, x, y, body) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![doc_key, page, x, y, body],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn pin_update(id: i64, body: String, db: State<'_, SubtextDb>) -> Result<(), String> {
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("note is empty".into());
    }
    if body.len() > 20_000 {
        return Err("note is too long".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_pins_table(&conn)?;
    let changed = conn
        .execute("UPDATE pins SET body = ?1 WHERE id = ?2", params![body, id])
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("note no longer exists".into());
    }
    Ok(())
}

#[tauri::command]
pub fn pin_delete(id: i64, db: State<'_, SubtextDb>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    ensure_pins_table(&conn)?;
    conn.execute("DELETE FROM pins WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}