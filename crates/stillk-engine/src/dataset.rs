use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;

use arrow_array::{
    Array, BooleanArray, Float32Array, Float64Array, Int32Array, Int64Array, StringArray,
    UInt32Array, UInt64Array,
};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{EngineError, Result};
use crate::files;
use crate::paths::resolve_under;

const PREVIEW_LIMIT: usize = 200;
const PROFILE_LIMIT: usize = 50_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Table {
    pub name: String,
    pub source: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnProfile {
    pub name: String,
    pub dtype: String,
    pub count: usize,
    pub nulls: usize,
    pub null_ratio: f64,
    pub unique: usize,
    pub mean: Option<f64>,
    pub std: Option<f64>,
    pub min: Option<f64>,
    pub q1: Option<f64>,
    pub median: Option<f64>,
    pub q3: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetProfile {
    pub rows: usize,
    pub columns: usize,
    pub null_cells: usize,
    pub columns_profile: Vec<ColumnProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationMatrix {
    pub columns: Vec<String>,
    pub values: Vec<Vec<Option<f64>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Distribution {
    pub column: String,
    pub bins: Vec<HistBin>,
    pub categories: Vec<CategoryCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistBin {
    pub start: f64,
    pub end: f64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryCount {
    pub value: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutlierHit {
    pub row: usize,
    pub column: String,
    pub value: f64,
    pub method: String,
    pub score: f64,
}

pub fn list_datasets(root: &Path) -> Result<Vec<String>> {
    Ok(
        files::list_by_ext(root, &["csv", "parquet", "json", "jsonl"])?
            .into_iter()
            .filter(|path| path.starts_with("data/") || path.starts_with("datasets/"))
            .collect(),
    )
}

pub fn load_file(root: &Path, rel: &str, limit: usize) -> Result<Table> {
    let path = resolve_under(root, rel)?;
    if !path.is_file() {
        return Err(EngineError::msg("arquivo não encontrado"));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "csv" => load_csv(&path, rel, limit),
        "json" | "jsonl" => load_json(&path, rel, limit),
        "parquet" => load_parquet(&path, rel, limit),
        _ => Err(EngineError::msg("formato não suportado")),
    }
}

pub fn preview(root: &Path, rel: &str) -> Result<Table> {
    load_file(root, rel, PREVIEW_LIMIT)
}

pub fn profile(root: &Path, rel: &str) -> Result<DatasetProfile> {
    let table = load_file(root, rel, PROFILE_LIMIT)?;
    Ok(profile_table(&table))
}

pub fn correlation(root: &Path, rel: &str) -> Result<CorrelationMatrix> {
    let table = load_file(root, rel, PROFILE_LIMIT)?;
    Ok(correlation_table(&table))
}

pub fn distribution(root: &Path, rel: &str, column: &str) -> Result<Distribution> {
    let table = load_file(root, rel, PROFILE_LIMIT)?;
    distribution_table(&table, column)
}

pub fn outliers(root: &Path, rel: &str, column: Option<&str>) -> Result<Vec<OutlierHit>> {
    let table = load_file(root, rel, PROFILE_LIMIT)?;
    Ok(outlier_table(&table, column))
}

pub fn profile_table(table: &Table) -> DatasetProfile {
    let mut columns_profile = Vec::new();
    let mut null_cells = 0;
    for (idx, name) in table.columns.iter().enumerate() {
        let values: Vec<Option<&str>> = table
            .rows
            .iter()
            .map(|row| row.get(idx).and_then(|v| v.as_deref()))
            .collect();
        let nulls = values.iter().filter(|v| is_null(**v)).count();
        null_cells += nulls;
        let present: Vec<&str> = values
            .iter()
            .copied()
            .flatten()
            .filter(|v| !is_null(Some(v)))
            .collect();
        let numeric: Vec<f64> = present.iter().filter_map(|v| v.parse().ok()).collect();
        let dtype = if !present.is_empty() && numeric.len() == present.len() {
            "number"
        } else {
            "string"
        };
        let mut unique = present.clone();
        unique.sort_unstable();
        unique.dedup();
        let stats = numeric_stats(&numeric);
        columns_profile.push(ColumnProfile {
            name: name.clone(),
            dtype: dtype.into(),
            count: table.rows.len(),
            nulls,
            null_ratio: if table.rows.is_empty() {
                0.0
            } else {
                nulls as f64 / table.rows.len() as f64
            },
            unique: unique.len(),
            mean: stats.as_ref().map(|s| s.mean),
            std: stats.as_ref().map(|s| s.std),
            min: stats.as_ref().map(|s| s.min),
            q1: stats.as_ref().map(|s| s.q1),
            median: stats.as_ref().map(|s| s.median),
            q3: stats.as_ref().map(|s| s.q3),
            max: stats.as_ref().map(|s| s.max),
        });
    }
    DatasetProfile {
        rows: table.rows.len(),
        columns: table.columns.len(),
        null_cells,
        columns_profile,
    }
}

pub fn correlation_table(table: &Table) -> CorrelationMatrix {
    let numeric_cols: Vec<(usize, String)> = table
        .columns
        .iter()
        .enumerate()
        .filter(|(idx, _)| column_is_numeric(table, *idx))
        .map(|(idx, name)| (idx, name.clone()))
        .collect();
    let names: Vec<String> = numeric_cols.iter().map(|(_, n)| n.clone()).collect();
    let mut values = vec![vec![None; names.len()]; names.len()];
    for i in 0..numeric_cols.len() {
        for j in 0..numeric_cols.len() {
            values[i][j] = pearson(&numeric_pairs(table, numeric_cols[i].0, numeric_cols[j].0));
        }
    }
    CorrelationMatrix {
        columns: names,
        values,
    }
}

pub fn distribution_table(table: &Table, column: &str) -> Result<Distribution> {
    let idx = table
        .columns
        .iter()
        .position(|c| c == column)
        .ok_or_else(|| EngineError::msg("coluna não encontrada"))?;
    let raw: Vec<&str> = table
        .rows
        .iter()
        .filter_map(|row| row.get(idx).and_then(|v| v.as_deref()))
        .filter(|v| !is_null(Some(v)))
        .collect();
    let numeric: Vec<f64> = raw.iter().filter_map(|v| v.parse().ok()).collect();
    if !raw.is_empty() && numeric.len() == raw.len() {
        let stats = numeric_stats(&numeric).unwrap();
        let bins_n = 12usize;
        let width = if (stats.max - stats.min).abs() < f64::EPSILON {
            1.0
        } else {
            (stats.max - stats.min) / bins_n as f64
        };
        let mut bins = (0..bins_n)
            .map(|i| HistBin {
                start: stats.min + width * i as f64,
                end: stats.min + width * (i as f64 + 1.0),
                count: 0,
            })
            .collect::<Vec<_>>();
        for value in numeric {
            let mut slot = ((value - stats.min) / width).floor() as usize;
            if slot >= bins_n {
                slot = bins_n - 1;
            }
            bins[slot].count += 1;
        }
        Ok(Distribution {
            column: column.into(),
            bins,
            categories: vec![],
        })
    } else {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for value in raw {
            *counts.entry(value.to_string()).or_default() += 1;
        }
        let mut categories: Vec<_> = counts
            .into_iter()
            .map(|(value, count)| CategoryCount { value, count })
            .collect();
        categories.sort_by_key(|category| std::cmp::Reverse(category.count));
        categories.truncate(20);
        Ok(Distribution {
            column: column.into(),
            bins: vec![],
            categories,
        })
    }
}

pub fn outlier_table(table: &Table, column: Option<&str>) -> Vec<OutlierHit> {
    let mut hits = Vec::new();
    for (idx, name) in table.columns.iter().enumerate() {
        if let Some(wanted) = column {
            if name != wanted {
                continue;
            }
        }
        if !column_is_numeric(table, idx) {
            continue;
        }
        let values: Vec<(usize, f64)> = table
            .rows
            .iter()
            .enumerate()
            .filter_map(|(row, cells)| {
                cells
                    .get(idx)
                    .and_then(|v| v.as_deref())
                    .and_then(|v| v.parse().ok())
                    .map(|value| (row, value))
            })
            .collect();
        let nums: Vec<f64> = values.iter().map(|(_, v)| *v).collect();
        let Some(stats) = numeric_stats(&nums) else {
            continue;
        };
        let iqr = stats.q3 - stats.q1;
        let low = stats.q1 - 1.5 * iqr;
        let high = stats.q3 + 1.5 * iqr;
        for (row, value) in values {
            if value < low || value > high {
                hits.push(OutlierHit {
                    row,
                    column: name.clone(),
                    value,
                    method: "iqr".into(),
                    score: if iqr.abs() < f64::EPSILON {
                        0.0
                    } else {
                        ((value - stats.median) / iqr).abs()
                    },
                });
            } else if stats.std > 0.0 {
                let z = ((value - stats.mean) / stats.std).abs();
                if z >= 3.0 {
                    hits.push(OutlierHit {
                        row,
                        column: name.clone(),
                        value,
                        method: "zscore".into(),
                        score: z,
                    });
                }
            }
        }
    }
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    hits.truncate(200);
    hits
}

pub fn psi(baseline: &[f64], current: &[f64], bins: usize) -> f64 {
    if baseline.is_empty() || current.is_empty() {
        return 0.0;
    }
    let min = baseline
        .iter()
        .chain(current.iter())
        .cloned()
        .fold(f64::INFINITY, f64::min);
    let max = baseline
        .iter()
        .chain(current.iter())
        .cloned()
        .fold(f64::NEG_INFINITY, f64::max);
    let width = if (max - min).abs() < f64::EPSILON {
        1.0
    } else {
        (max - min) / bins as f64
    };
    let mut base_counts = vec![0.0; bins];
    let mut cur_counts = vec![0.0; bins];
    for value in baseline {
        let mut slot = ((value - min) / width).floor() as usize;
        if slot >= bins {
            slot = bins - 1;
        }
        base_counts[slot] += 1.0;
    }
    for value in current {
        let mut slot = ((value - min) / width).floor() as usize;
        if slot >= bins {
            slot = bins - 1;
        }
        cur_counts[slot] += 1.0;
    }
    let mut score = 0.0;
    for i in 0..bins {
        let b = (base_counts[i] / baseline.len() as f64).max(1e-6);
        let c = (cur_counts[i] / current.len() as f64).max(1e-6);
        score += (c - b) * (c / b).ln();
    }
    score
}

fn load_csv(path: &Path, name: &str, limit: usize) -> Result<Table> {
    let mut reader = csv::Reader::from_path(path)?;
    let columns = reader
        .headers()?
        .iter()
        .map(|h| h.to_string())
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    let mut truncated = false;
    for (i, record) in reader.records().enumerate() {
        if i >= limit {
            truncated = true;
            break;
        }
        let record = record?;
        rows.push(
            record
                .iter()
                .map(|cell| {
                    if cell.trim().is_empty() {
                        None
                    } else {
                        Some(cell.to_string())
                    }
                })
                .collect(),
        );
    }
    Ok(Table {
        name: name.into(),
        source: "csv".into(),
        columns,
        rows,
        truncated,
    })
}

fn load_json(path: &Path, name: &str, limit: usize) -> Result<Table> {
    let raw = std::fs::read_to_string(path)?;
    let values = if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
        raw.lines()
            .filter(|line| !line.trim().is_empty())
            .map(serde_json::from_str)
            .collect::<std::result::Result<Vec<Value>, _>>()?
    } else {
        let value: Value = serde_json::from_str(&raw)?;
        match value {
            Value::Array(items) => items,
            Value::Object(map) => map
                .get("data")
                .and_then(|v| v.as_array())
                .cloned()
                .ok_or_else(|| EngineError::msg("JSON precisa ser uma lista de objetos"))?,
            _ => return Err(EngineError::msg("JSON precisa ser uma lista de objetos")),
        }
    };
    let truncated = values.len() > limit;
    let slice = values.into_iter().take(limit).collect::<Vec<_>>();
    let mut columns = Vec::new();
    for item in &slice {
        if let Some(obj) = item.as_object() {
            for key in obj.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
    }
    let rows = slice
        .iter()
        .map(|item| {
            columns
                .iter()
                .map(|col| match item.get(col) {
                    None | Some(Value::Null) => None,
                    Some(Value::String(text)) => Some(text.clone()),
                    Some(other) => Some(other.to_string()),
                })
                .collect()
        })
        .collect();
    Ok(Table {
        name: name.into(),
        source: "json".into(),
        columns,
        rows,
        truncated,
    })
}

fn load_parquet(path: &Path, name: &str, limit: usize) -> Result<Table> {
    let file = File::open(path)?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let reader = builder.build()?;
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    let mut truncated = false;
    for batch in reader {
        let batch = batch?;
        if columns.is_empty() {
            columns = batch
                .schema()
                .fields()
                .iter()
                .map(|field| field.name().clone())
                .collect();
        }
        for row_idx in 0..batch.num_rows() {
            if rows.len() >= limit {
                truncated = true;
                break;
            }
            let mut row = Vec::new();
            for col_idx in 0..batch.num_columns() {
                row.push(array_value(batch.column(col_idx).as_ref(), row_idx));
            }
            rows.push(row);
        }
        if truncated {
            break;
        }
    }
    Ok(Table {
        name: name.into(),
        source: "parquet".into(),
        columns,
        rows,
        truncated,
    })
}

fn array_value(array: &dyn Array, idx: usize) -> Option<String> {
    if array.is_null(idx) {
        return None;
    }
    if let Some(values) = array.as_any().downcast_ref::<StringArray>() {
        return Some(values.value(idx).to_string());
    }
    if let Some(values) = array.as_any().downcast_ref::<Float64Array>() {
        return Some(values.value(idx).to_string());
    }
    if let Some(values) = array.as_any().downcast_ref::<Float32Array>() {
        return Some(values.value(idx).to_string());
    }
    if let Some(values) = array.as_any().downcast_ref::<Int64Array>() {
        return Some(values.value(idx).to_string());
    }
    if let Some(values) = array.as_any().downcast_ref::<Int32Array>() {
        return Some(values.value(idx).to_string());
    }
    if let Some(values) = array.as_any().downcast_ref::<UInt64Array>() {
        return Some(values.value(idx).to_string());
    }
    if let Some(values) = array.as_any().downcast_ref::<UInt32Array>() {
        return Some(values.value(idx).to_string());
    }
    if let Some(values) = array.as_any().downcast_ref::<BooleanArray>() {
        return Some(values.value(idx).to_string());
    }
    Some(format!("{array:?}"))
}

fn is_null(value: Option<&str>) -> bool {
    match value {
        None => true,
        Some(text) => {
            let trimmed = text.trim();
            trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("null")
                || trimmed.eq_ignore_ascii_case("nan")
                || trimmed.eq_ignore_ascii_case("na")
        }
    }
}

fn column_is_numeric(table: &Table, idx: usize) -> bool {
    let mut seen = 0;
    let mut numeric = 0;
    for row in &table.rows {
        if let Some(Some(value)) = row.get(idx) {
            if is_null(Some(value)) {
                continue;
            }
            seen += 1;
            if value.parse::<f64>().is_ok() {
                numeric += 1;
            }
        }
    }
    seen > 0 && numeric == seen
}

struct NumStats {
    mean: f64,
    std: f64,
    min: f64,
    q1: f64,
    median: f64,
    q3: f64,
    max: f64,
}

fn numeric_stats(values: &[f64]) -> Option<NumStats> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
    let var = sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / sorted.len() as f64;
    Some(NumStats {
        mean,
        std: var.sqrt(),
        min: sorted[0],
        q1: percentile(&sorted, 0.25),
        median: percentile(&sorted, 0.5),
        q3: percentile(&sorted, 0.75),
        max: sorted[sorted.len() - 1],
    })
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn numeric_pairs(table: &Table, a: usize, b: usize) -> Vec<(f64, f64)> {
    table
        .rows
        .iter()
        .filter_map(|row| {
            let left = row.get(a)?.as_deref()?.parse().ok()?;
            let right = row.get(b)?.as_deref()?.parse().ok()?;
            Some((left, right))
        })
        .collect()
}

fn pearson(pairs: &[(f64, f64)]) -> Option<f64> {
    if pairs.len() < 2 {
        return None;
    }
    let n = pairs.len() as f64;
    let mean_x = pairs.iter().map(|p| p.0).sum::<f64>() / n;
    let mean_y = pairs.iter().map(|p| p.1).sum::<f64>() / n;
    let mut num = 0.0;
    let mut den_x = 0.0;
    let mut den_y = 0.0;
    for (x, y) in pairs {
        let dx = x - mean_x;
        let dy = y - mean_y;
        num += dx * dy;
        den_x += dx * dx;
        den_y += dy * dy;
    }
    let den = (den_x * den_y).sqrt();
    if den == 0.0 {
        None
    } else {
        Some(num / den)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_nulls_and_outliers() {
        let table = Table {
            name: "t".into(),
            source: "csv".into(),
            columns: vec!["x".into(), "y".into()],
            rows: vec![
                vec![Some("1".into()), Some("a".into())],
                vec![Some("2".into()), None],
                vec![Some("3".into()), Some("b".into())],
                vec![Some("100".into()), Some("a".into())],
            ],
            truncated: false,
        };
        let profile = profile_table(&table);
        assert_eq!(profile.columns_profile[1].nulls, 1);
        let hits = outlier_table(&table, Some("x"));
        assert!(!hits.is_empty());
    }

    fn sample_root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/iris-classifier")
    }

    #[test]
    fn loads_iris_csv_json_and_parquet() {
        let root = sample_root();
        let csv = preview(&root, "data/iris.csv").unwrap();
        let json = preview(&root, "data/iris.json").unwrap();
        let parquet = preview(&root, "data/iris.parquet").unwrap();
        assert!(csv.columns.contains(&"species".into()));
        assert_eq!(csv.rows.len(), 150);
        assert_eq!(json.rows.len(), 4);
        assert!(json.columns.contains(&"species".into()));
        assert_eq!(parquet.columns, csv.columns);
        assert_eq!(parquet.rows.len(), csv.rows.len());
    }
}
