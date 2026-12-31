use anyhow::Context;
use rusqlite::{params, Connection};

#[derive(Clone)]
#[allow(dead_code)] // mime/created_at 入库保存，仅部分场景读取
pub struct Video {
    pub id: i64,
    pub code: String,
    pub title: String,
    pub filename: String,
    pub orig_name: String,
    pub mime: String,
    pub size: i64,
    pub scan_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl Video {
    fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: r.get(0)?,
            code: r.get(1)?,
            title: r.get(2)?,
            filename: r.get(3)?,
            orig_name: r.get(4)?,
            mime: r.get(5)?,
            size: r.get(6)?,
            scan_count: r.get(7)?,
            created_at: r.get(8)?,
            updated_at: r.get(9)?,
        })
    }
}

pub fn open(path: &std::path::Path) -> anyhow::Result<Connection> {
    let conn = Connection::open(path)
        .with_context(|| format!("打开数据库失败: {}", path.display()))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

pub fn migrate(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS videos (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            code        TEXT NOT NULL UNIQUE,
            title       TEXT NOT NULL,
            filename    TEXT NOT NULL,
            orig_name   TEXT NOT NULL,
            mime        TEXT NOT NULL DEFAULT 'video/mp4',
            size        INTEGER NOT NULL DEFAULT 0,
            scan_count  INTEGER NOT NULL DEFAULT 0,
            created_at  TEXT NOT NULL DEFAULT (datetime('now','localtime')),
            updated_at  TEXT NOT NULL DEFAULT (datetime('now','localtime'))
        );
        CREATE INDEX IF NOT EXISTS idx_videos_code ON videos(code);",
    )?;
    Ok(())
}

/// 新增视频记录；code 冲突时由调用方重试。返回新 id。
pub fn insert(
    conn: &Connection,
    code: &str,
    title: &str,
    filename: &str,
    orig_name: &str,
    mime: &str,
    size: i64,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO videos (code, title, filename, orig_name, mime, size)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![code, title, filename, orig_name, mime, size],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list(conn: &Connection) -> anyhow::Result<Vec<Video>> {
    let mut stmt = conn.prepare(
        "SELECT id, code, title, filename, orig_name, mime, size, scan_count, created_at, updated_at
         FROM videos ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([], |r| Video::from_row(r))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_by_id(conn: &Connection, id: i64) -> anyhow::Result<Option<Video>> {
    let mut stmt = conn.prepare(
        "SELECT id, code, title, filename, orig_name, mime, size, scan_count, created_at, updated_at
         FROM videos WHERE id = ?1",
    )?;
    let mut rows = stmt.query_map([id], |r| Video::from_row(r))?;
    Ok(rows.next().transpose()?)
}

pub fn get_by_code(conn: &Connection, code: &str) -> anyhow::Result<Option<Video>> {
    let mut stmt = conn.prepare(
        "SELECT id, code, title, filename, orig_name, mime, size, scan_count, created_at, updated_at
         FROM videos WHERE code = ?1",
    )?;
    let mut rows = stmt.query_map([code], |r| Video::from_row(r))?;
    Ok(rows.next().transpose()?)
}

/// 替换视频文件：只改文件，code 不变（二维码不变）。
/// 返回旧文件名，调用方负责删除旧文件。
pub fn replace_file(
    conn: &Connection,
    id: i64,
    filename: &str,
    orig_name: &str,
    mime: &str,
    size: i64,
) -> anyhow::Result<Option<String>> {
    let old: Option<String> = conn
        .query_row("SELECT filename FROM videos WHERE id = ?1", [id], |r| r.get(0))
        .ok();
    if old.is_none() {
        return Ok(None);
    }
    conn.execute(
        "UPDATE videos
         SET filename = ?2, orig_name = ?3, mime = ?4, size = ?5,
             updated_at = datetime('now','localtime')
         WHERE id = ?1",
        params![id, filename, orig_name, mime, size],
    )?;
    Ok(old)
}

pub fn rename(conn: &Connection, id: i64, title: &str) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE videos SET title = ?2, updated_at = datetime('now','localtime') WHERE id = ?1",
        params![id, title],
    )?;
    Ok(())
}

/// 删除记录，返回存储文件名（调用方负责删文件）
pub fn delete(conn: &Connection, id: i64) -> anyhow::Result<Option<String>> {
    let filename: Option<String> = conn
        .query_row("SELECT filename FROM videos WHERE id = ?1", [id], |r| r.get(0))
        .ok();
    if filename.is_none() {
        return Ok(None);
    }
    conn.execute("DELETE FROM videos WHERE id = ?1", [id])?;
    Ok(filename)
}

pub fn bump_scan(conn: &Connection, id: i64) -> anyhow::Result<()> {
    conn.execute("UPDATE videos SET scan_count = scan_count + 1 WHERE id = ?1", [id])?;
    Ok(())
}
