-- 001_init.sql
-- Esquema inicial para almacenamiento desktop (solo SQLite).

CREATE TABLE IF NOT EXISTS songs (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    original_audio_path TEXT,
    bpm REAL,
    duration_seconds REAL
);

CREATE TABLE IF NOT EXISTS song_versions (
    id TEXT PRIMARY KEY,
    song_id TEXT NOT NULL,
    label TEXT NOT NULL,
    notes_json TEXT NOT NULL,
    midi_blob BLOB,
    rendered_audio_path TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY(song_id) REFERENCES songs(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_song_versions_song_id ON song_versions(song_id);
