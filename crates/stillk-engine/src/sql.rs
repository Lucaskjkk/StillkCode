use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPoolOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Column, Row};

use crate::dataset::Table;
use crate::error::{EngineError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SqlQuery {
    pub engine: String,
    pub url: String,
    pub query: String,
}

const READONLY_HEADS: &[&str] = &["select", "with", "show", "describe", "explain"];
const MUTATING_WORDS: &[&str] = &[
    "insert",
    "update",
    "delete",
    "drop",
    "alter",
    "create",
    "truncate",
    "grant",
    "revoke",
    "copy",
    "merge",
    "replace",
    "vacuum",
    "execute",
    "prepare",
    "deallocate",
    "refresh",
    "call",
];

pub fn assert_readonly(query: &str) -> Result<()> {
    let trimmed = query.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() {
        return Err(EngineError::msg("consulta vazia"));
    }
    if trimmed.contains(';') {
        return Err(EngineError::msg("envie uma consulta por vez"));
    }
    let scanned = strip_sql_literals(trimmed);
    let mut words = scanned.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    let head = words
        .find(|word| !word.is_empty())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !READONLY_HEADS.contains(&head.as_str()) {
        return Err(EngineError::msg(
            "o explorador aceita apenas consultas de leitura",
        ));
    }
    for word in scanned.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if word.is_empty() {
            continue;
        }
        let lowered = word.to_ascii_lowercase();
        if MUTATING_WORDS.contains(&lowered.as_str()) {
            return Err(EngineError::msg(
                "o explorador aceita apenas consultas de leitura",
            ));
        }
    }
    Ok(())
}

fn strip_sql_literals(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    let mut chars = query.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' || ch == '"' {
            out.push(' ');
            while let Some(next) = chars.next() {
                if next == ch {
                    if chars.peek() == Some(&ch) {
                        chars.next();
                        continue;
                    }
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub async fn run_query(engine: &str, url: &str, query: &str) -> Result<Table> {
    assert_readonly(query)?;
    match engine {
        "postgres" | "postgresql" => query_postgres(url, query).await,
        "mysql" => query_mysql(url, query).await,
        _ => Err(EngineError::msg("use postgres ou mysql")),
    }
}

async fn query_postgres(url: &str, query: &str) -> Result<Table> {
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(8))
        .connect(url)
        .await?;
    let rows = sqlx::query(query).fetch_all(&pool).await?;
    let columns = rows
        .first()
        .map(|row| {
            row.columns()
                .iter()
                .map(|col| col.name().to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut table_rows = Vec::new();
    for row in rows.iter().take(500) {
        let mut cells = Vec::new();
        for idx in 0..row.columns().len() {
            cells.push(pg_cell(row, idx));
        }
        table_rows.push(cells);
    }
    pool.close().await;
    Ok(Table {
        name: "postgres".into(),
        source: "postgres".into(),
        columns,
        rows: table_rows,
        truncated: rows.len() > 500,
    })
}

async fn query_mysql(url: &str, query: &str) -> Result<Table> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(8))
        .connect(url)
        .await?;
    let rows = sqlx::query(query).fetch_all(&pool).await?;
    let columns = rows
        .first()
        .map(|row| {
            row.columns()
                .iter()
                .map(|col| col.name().to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut table_rows = Vec::new();
    for row in rows.iter().take(500) {
        let mut cells = Vec::new();
        for idx in 0..row.columns().len() {
            cells.push(mysql_cell(row, idx));
        }
        table_rows.push(cells);
    }
    pool.close().await;
    Ok(Table {
        name: "mysql".into(),
        source: "mysql".into(),
        columns,
        rows: table_rows,
        truncated: rows.len() > 500,
    })
}

fn pg_cell(row: &sqlx::postgres::PgRow, idx: usize) -> Option<String> {
    if let Ok(value) = row.try_get::<Option<String>, _>(idx) {
        return value;
    }
    if let Ok(value) = row.try_get::<Option<i64>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    if let Ok(value) = row.try_get::<Option<i32>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    if let Ok(value) = row.try_get::<Option<f64>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    if let Ok(value) = row.try_get::<Option<bool>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    None
}

fn mysql_cell(row: &sqlx::mysql::MySqlRow, idx: usize) -> Option<String> {
    if let Ok(value) = row.try_get::<Option<String>, _>(idx) {
        return value;
    }
    if let Ok(value) = row.try_get::<Option<i64>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    if let Ok(value) = row.try_get::<Option<i32>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    if let Ok(value) = row.try_get::<Option<f64>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    if let Ok(value) = row.try_get::<Option<bool>, _>(idx) {
        return value.map(|v| v.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_plain_select_and_with() {
        assert!(assert_readonly("SELECT sepal_length FROM iris").is_ok());
        assert!(assert_readonly("WITH ranked AS (SELECT 1 AS n) SELECT n FROM ranked").is_ok());
        assert!(assert_readonly("SHOW TABLES").is_ok());
        assert!(assert_readonly("EXPLAIN SELECT 1").is_ok());
    }

    #[test]
    fn rejects_mutating_statements() {
        assert!(assert_readonly("DELETE FROM iris").is_err());
        assert!(assert_readonly("SELECT 1; DROP TABLE iris").is_err());
        assert!(
            assert_readonly("WITH gone AS (DELETE FROM iris RETURNING *) SELECT * FROM gone")
                .is_err()
        );
        assert!(assert_readonly("EXPLAIN ANALYZE DELETE FROM iris").is_err());
    }

    #[test]
    fn ignores_mutating_words_inside_strings() {
        assert!(assert_readonly("SELECT 'delete from iris' AS note").is_ok());
    }
}
