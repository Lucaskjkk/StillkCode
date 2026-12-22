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

pub fn assert_readonly(query: &str) -> Result<()> {
    let trimmed = query.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() {
        return Err(EngineError::msg("consulta vazia"));
    }
    if trimmed.contains(';') {
        return Err(EngineError::msg("envie uma consulta por vez"));
    }
    let head = trimmed
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if head != "select" && head != "with" && head != "show" && head != "describe" && head != "explain"
    {
        return Err(EngineError::msg(
            "o explorador aceita apenas consultas de leitura",
        ));
    }
    Ok(())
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
            cells.push(pg_cell(&row, idx));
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
            cells.push(mysql_cell(&row, idx));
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
