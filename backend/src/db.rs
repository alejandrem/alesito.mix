#![cfg(feature = "sqlite")]

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub struct Database {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Song {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub original_audio_path: Option<String>,
    pub bpm: Option<f64>,
    pub duration_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongVersion {
    pub id: String,
    pub song_id: String,
    pub label: String,
    pub notes_json: String,
    pub midi_blob: Option<Vec<u8>>,
    pub rendered_audio_path: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewSong {
    pub name: String,
    pub original_audio_path: Option<String>,
    pub bpm: Option<f64>,
    pub duration_seconds: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewSongVersion {
    pub label: String,
    pub notes_json: String,
    pub midi_blob: Option<Vec<u8>>,
    pub rendered_audio_path: Option<String>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "db lock".to_string())?;
        run_migrations(&conn)
    }

    pub fn create_song(&self, input: NewSong) -> Result<Song, String> {
        let song = Song {
            id: Uuid::new_v4().to_string(),
            name: input.name,
            created_at: now_iso(),
            original_audio_path: input.original_audio_path,
            bpm: input.bpm,
            duration_seconds: input.duration_seconds,
        };
        let conn = self.conn.lock().map_err(|_| "db lock".to_string())?;
        conn.execute(
            "INSERT INTO songs (id, name, created_at, original_audio_path, bpm, duration_seconds)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                song.id,
                song.name,
                song.created_at,
                song.original_audio_path,
                song.bpm,
                song.duration_seconds
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(song)
    }

    pub fn list_songs(&self) -> Result<Vec<Song>, String> {
        let conn = self.conn.lock().map_err(|_| "db lock".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, name, created_at, original_audio_path, bpm, duration_seconds FROM songs ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Song {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                    original_audio_path: row.get(3)?,
                    bpm: row.get(4)?,
                    duration_seconds: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        collect_rows(rows)
    }

    pub fn get_song(&self, id: &str) -> Result<Option<Song>, String> {
        let conn = self.conn.lock().map_err(|_| "db lock".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, name, created_at, original_audio_path, bpm, duration_seconds FROM songs WHERE id = ?1")
            .map_err(|e| e.to_string())?;
        stmt.query_row([id], |row| {
            Ok(Song {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
                original_audio_path: row.get(3)?,
                bpm: row.get(4)?,
                duration_seconds: row.get(5)?,
            })
        })
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn create_version(
        &self,
        song_id: &str,
        input: NewSongVersion,
    ) -> Result<SongVersion, String> {
        if self.get_song(song_id)?.is_none() {
            return Err("song not found".to_string());
        }
        let version = SongVersion {
            id: Uuid::new_v4().to_string(),
            song_id: song_id.to_string(),
            label: input.label,
            notes_json: input.notes_json,
            midi_blob: input.midi_blob,
            rendered_audio_path: input.rendered_audio_path,
            created_at: now_iso(),
        };
        let conn = self.conn.lock().map_err(|_| "db lock".to_string())?;
        conn.execute(
            "INSERT INTO song_versions (id, song_id, label, notes_json, midi_blob, rendered_audio_path, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                version.id,
                version.song_id,
                version.label,
                version.notes_json,
                version.midi_blob,
                version.rendered_audio_path,
                version.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(version)
    }

    pub fn list_versions(&self, song_id: &str) -> Result<Vec<SongVersion>, String> {
        let conn = self.conn.lock().map_err(|_| "db lock".to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, song_id, label, notes_json, midi_blob, rendered_audio_path, created_at FROM song_versions WHERE song_id = ?1 ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([song_id], |row| {
                Ok(SongVersion {
                    id: row.get(0)?,
                    song_id: row.get(1)?,
                    label: row.get(2)?,
                    notes_json: row.get(3)?,
                    midi_blob: row.get(4)?,
                    rendered_audio_path: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        collect_rows(rows)
    }
}

include!(concat!(env!("OUT_DIR"), "/migrations.rs"));

fn run_migrations(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS _migrations (
            id TEXT PRIMARY KEY,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(|e| e.to_string())?;

    for (id, sql) in MIGRATIONS {
        if migration_applied(conn, id)? {
            continue;
        }
        apply_migration(conn, id, sql)?;
    }
    Ok(())
}

fn migration_applied(conn: &Connection, id: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare("SELECT 1 FROM _migrations WHERE id = ?1 LIMIT 1")
        .map_err(|e| e.to_string())?;
    let exists = stmt.exists([id]).map_err(|e| e.to_string())?;
    Ok(exists)
}

fn apply_migration(conn: &Connection, id: &str, sql: &str) -> Result<(), String> {
    conn.execute_batch(sql)
        .map_err(|e| format!("migration {id}: {e}"))?;
    conn.execute(
        "INSERT INTO _migrations (id, applied_at) VALUES (?1, ?2)",
        params![id, now_iso()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn collect_rows<T>(
    rows: rusqlite::MappedRows<'_, impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>>,
) -> Result<Vec<T>, String> {
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

fn now_iso() -> String {
    // Simple ISO-like timestamp without extra deps.
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{secs}")
}

pub fn default_db_path() -> PathBuf {
    if let Ok(path) = std::env::var("SQLITE_PATH") {
        return PathBuf::from(path);
    }
    PathBuf::from("./data/alesito.db")
}
