use std::fs;
use std::path::Path;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use walkdir::WalkDir;

use crate::dataset;
use crate::error::Result;
use crate::files;
use crate::paths::rel_from_root;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopilotReport {
    pub summary: String,
    pub findings: Vec<Finding>,
    pub suggestions: Vec<String>,
    pub generated_pipeline: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopilotAnswer {
    pub answer: String,
    pub sources: Vec<String>,
}

pub fn analyze_project(root: &Path) -> Result<CopilotReport> {
    let mut findings = Vec::new();
    let mut suggestions = Vec::new();
    let files = collect_sources(root);
    let datasets = dataset::list_datasets(root).unwrap_or_default();

    if files.is_empty() {
        findings.push(Finding {
            severity: "info".into(),
            title: "Projeto sem código de treino".into(),
            detail: "Não encontrei arquivos Python, R, Julia ou notebooks.".into(),
            path: None,
        });
    }

    for rel in &files {
        let Ok(text) = fs::read_to_string(root.join(rel)) else {
            continue;
        };
        findings.extend(scan_leakage(rel, &text));
        findings.extend(scan_training_errors(rel, &text));
        if text.contains("fit_transform") && text.contains("train_test_split") {
            let fit_at = text.find("fit_transform").unwrap_or(0);
            let split_at = text.find("train_test_split").unwrap_or(usize::MAX);
            if fit_at < split_at {
                findings.push(Finding {
                    severity: "high".into(),
                    title: "Possível data leakage no pré-processamento".into(),
                    detail: "fit_transform aparece antes de train_test_split. Ajuste o scaler só no conjunto de treino.".into(),
                    path: Some(rel.clone()),
                });
            }
        }
    }

    for rel in datasets.iter().take(4) {
        if let Ok(profile) = dataset::profile(root, rel) {
            for column in &profile.columns_profile {
                if column.null_ratio > 0.2 {
                    findings.push(Finding {
                        severity: "medium".into(),
                        title: format!("Muitos nulos em {}", column.name),
                        detail: format!(
                            "{} tem {:.0}% de valores nulos em {}.",
                            column.name,
                            column.null_ratio * 100.0,
                            rel
                        ),
                        path: Some(rel.clone()),
                    });
                }
                let lowered = column.name.to_ascii_lowercase();
                if ["target", "label", "y", "class"].contains(&lowered.as_str()) {
                    suggestions.push(format!(
                        "A coluna {} em {} parece o alvo. Confirme que ela não entra nas features.",
                        column.name, rel
                    ));
                }
            }
            if let Ok(corr) = dataset::correlation(root, rel) {
                for i in 0..corr.columns.len() {
                    for j in (i + 1)..corr.columns.len() {
                        if let Some(value) = corr.values[i][j] {
                            if value.abs() > 0.95 {
                                findings.push(Finding {
                                    severity: "medium".into(),
                                    title: "Colunas quase duplicadas".into(),
                                    detail: format!(
                                        "{} e {} têm correlação {:.2} em {}.",
                                        corr.columns[i], corr.columns[j], value, rel
                                    ),
                                    path: Some(rel.clone()),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    if findings
        .iter()
        .any(|f| f.title.contains("leakage") || f.title.contains("alvo"))
    {
        suggestions.push("Separe o alvo antes de qualquer transformação e valide o split temporal se houver datas.".into());
    }
    suggestions.push(
        "Registre hiperparâmetros e métricas em cada treino para comparar runs sem planilha."
            .into(),
    );
    suggestions
        .push("Guarde o dataset de referência do deploy para medir data drift depois.".into());

    let preferred = datasets
        .iter()
        .find(|path| path.ends_with("iris.csv") || path.ends_with("train.csv"))
        .or(datasets.first())
        .map(|s| s.as_str());
    let generated = generate_pipeline(root, preferred);
    let high = findings.iter().filter(|f| f.severity == "high").count();
    Ok(CopilotReport {
        summary: format!(
            "Analisei {} arquivos de código e {} datasets. {} achados de alta severidade.",
            files.len(),
            datasets.len(),
            high
        ),
        findings,
        suggestions,
        generated_pipeline: generated,
    })
}

pub fn ask(root: &Path, question: &str) -> Result<CopilotAnswer> {
    let q = question.to_ascii_lowercase();
    if let Some(answer) = explain_algorithm(&q) {
        return Ok(CopilotAnswer {
            answer,
            sources: vec!["base local de algoritmos".into()],
        });
    }
    if q.contains("leak") || q.contains("vazamento") {
        let report = analyze_project(root)?;
        let leaks: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.severity == "high" || f.title.to_lowercase().contains("leak"))
            .map(|f| format!("- {}: {}", f.title, f.detail))
            .collect();
        return Ok(CopilotAnswer {
            answer: if leaks.is_empty() {
                "Não encontrei padrões óbvios de data leakage no projeto atual.".into()
            } else {
                format!("Sinais de leakage:\n{}", leaks.join("\n"))
            },
            sources: report
                .findings
                .iter()
                .filter_map(|f| f.path.clone())
                .collect(),
        });
    }
    if q.contains("feature") || q.contains("variáv") {
        return Ok(CopilotAnswer {
            answer: suggest_features(root)?,
            sources: dataset::list_datasets(root).unwrap_or_default(),
        });
    }
    if q.contains("pipeline") {
        let datasets = dataset::list_datasets(root).unwrap_or_default();
        return Ok(CopilotAnswer {
            answer: generate_pipeline(root, datasets.first().map(|s| s.as_str()))
                .unwrap_or_else(|| "Abra um dataset CSV para eu gerar um pipeline.".into()),
            sources: datasets,
        });
    }
    if q.contains("erro") || q.contains("error") || q.contains("treino") {
        let report = analyze_project(root)?;
        let errors: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.title.to_lowercase().contains("erro") || f.severity == "high")
            .map(|f| format!("- {}: {}", f.title, f.detail))
            .collect();
        return Ok(CopilotAnswer {
            answer: if errors.is_empty() {
                "Não vi erros de treino óbvios no código. Rode o script e envie o traceback se falhar.".into()
            } else {
                errors.join("\n")
            },
            sources: vec![],
        });
    }
    if q.contains("otimiz") || q.contains("melhor") {
        return Ok(CopilotAnswer {
            answer: "Para otimizar: 1) fixe um baseline simples; 2) trate nulos e outliers; 3) compare 2 ou 3 famílias de modelo; 4) busque hiperparâmetros só no conjunto de validação; 5) registre cada run com loss, accuracy e o artefato exportado.".into(),
            sources: vec![],
        });
    }
    let report = analyze_project(root)?;
    Ok(CopilotAnswer {
        answer: format!(
            "{}\n\nPergunte sobre um algoritmo, leakage, features, pipeline ou erros de treino.",
            report.summary
        ),
        sources: vec![],
    })
}

pub fn generate_pipeline(root: &Path, dataset_rel: Option<&str>) -> Option<String> {
    let rel = dataset_rel?;
    let profile = dataset::profile(root, rel).ok()?;
    let target = profile
        .columns_profile
        .iter()
        .find(|c| {
            let name = c.name.to_ascii_lowercase();
            name == "target"
                || name == "label"
                || name == "species"
                || name == "class"
                || name == "y"
        })
        .map(|c| c.name.clone())
        .or_else(|| profile.columns_profile.last().map(|c| c.name.clone()))?;
    let numeric: Vec<_> = profile
        .columns_profile
        .iter()
        .filter(|c| c.dtype == "number" && c.name != target)
        .map(|c| c.name.clone())
        .collect();
    let task = if profile
        .columns_profile
        .iter()
        .find(|c| c.name == target)
        .map(|c| c.dtype == "string" || c.unique <= 12)
        .unwrap_or(true)
    {
        "classification"
    } else {
        "regression"
    };
    Some(format!(
        r#"# Pipeline gerado pelo Stillk Copilot
# dataset: {rel}
# tarefa: {task}
# alvo: {target}
# features numéricas: {features}

from pathlib import Path
import csv
import json
import math
import random

ROOT = Path(__file__).resolve().parent
DATA = ROOT / "{rel}"
TARGET = "{target}"
FEATURES = {features_lit}

def load_rows():
    with DATA.open(newline="", encoding="utf-8") as handle:
        return list(csv.DictReader(handle))

def to_float(value):
    try:
        return float(value)
    except (TypeError, ValueError):
        return None

def split(rows, ratio=0.8, seed=7):
    rows = rows[:]
    random.Random(seed).shuffle(rows)
    cut = int(len(rows) * ratio)
    return rows[:cut], rows[cut:]

def train(rows):
    # baseline linear / centroides — substitua pelo modelo do experimento
    return {{"task": "{task}", "target": TARGET, "features": FEATURES, "rows": len(rows)}}

if __name__ == "__main__":
    rows = load_rows()
    train_rows, test_rows = split(rows)
    model = train(train_rows)
    Path("artifacts").mkdir(exist_ok=True)
    Path("artifacts/pipeline-model.json").write_text(json.dumps(model, indent=2), encoding="utf-8")
    print(f"treino={{len(train_rows)}} teste={{len(test_rows)}}")
"#,
        features = numeric.join(", "),
        features_lit = serde_json::to_string(&numeric).unwrap_or_else(|_| "[]".into()),
    ))
}

fn collect_sources(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = rel_from_root(root, entry.path());
        if rel
            .split('/')
            .any(|p| p.starts_with('.') || p == "node_modules" || p == "target")
        {
            continue;
        }
        if files::language_for(&rel).is_some()
            && (rel.ends_with(".py")
                || rel.ends_with(".r")
                || rel.ends_with(".R")
                || rel.ends_with(".jl")
                || rel.ends_with(".ipynb"))
        {
            out.push(rel);
        }
    }
    out
}

fn scan_leakage(path: &str, text: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    let target_in_features =
        Regex::new(r#"(?i)(features|X)\s*=\s*.*\b(target|label|species)\b"#).ok();
    if target_in_features
        .as_ref()
        .map(|re| re.is_match(text))
        .unwrap_or(false)
    {
        findings.push(Finding {
            severity: "high".into(),
            title: "Alvo presente nas features".into(),
            detail: "O código parece incluir a coluna alvo entre as features.".into(),
            path: Some(path.into()),
        });
    }
    if text.contains("fit(")
        && text.contains("test")
        && text.contains("scaler")
        && !text.contains("transform(")
    {
        findings.push(Finding {
            severity: "medium".into(),
            title: "Scaler pode ter sido ajustado no teste".into(),
            detail: "Há scaler e menção a teste sem um transform separado. Confirme o fluxo treino/teste.".into(),
            path: Some(path.into()),
        });
    }
    findings
}

fn scan_training_errors(path: &str, text: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    if text.contains("Traceback") || text.contains("CUDA out of memory") {
        findings.push(Finding {
            severity: "high".into(),
            title: "Erro de treinamento registrado no arquivo".into(),
            detail: "O arquivo contém um traceback ou falta de memória. Revise o último run."
                .into(),
            path: Some(path.into()),
        });
    }
    if text.contains("epochs") && text.contains("loss") && text.contains("nan") {
        findings.push(Finding {
            severity: "medium".into(),
            title: "Loss possivelmente instável".into(),
            detail: "Há menção a NaN junto de loss. Verifique learning rate e normalização.".into(),
            path: Some(path.into()),
        });
    }
    findings
}

fn explain_algorithm(question: &str) -> Option<String> {
    let pairs = [
        (
            "regressão logística",
            "A regressão logística estima a probabilidade de uma classe com uma combinação linear das features passada por uma sigmoide. Serve bem como baseline interpretável em classificação binária.",
        ),
        (
            "logistic",
            "Logistic regression maps a linear score through a sigmoid to estimate class probability. It is a strong, inspectable baseline for binary classification.",
        ),
        (
            "random forest",
            "Random forest treina várias árvores em amostras bootstrap e combina os votos. Reduz overfitting de uma árvore única e lida bem com relações não lineares.",
        ),
        (
            "gradient boosting",
            "Gradient boosting adiciona árvores em sequência, cada uma corrigindo o erro residual da anterior. Costuma ganhar em tabelas, mas pede cuidado com overfitting e learning rate.",
        ),
        (
            "k-means",
            "K-means agrupa pontos pelo centroide mais próximo e atualiza os centros até estabilizar. Precisa de escala nas features e de um k escolhido com cuidado.",
        ),
        (
            "pca",
            "PCA projeta os dados nos eixos de maior variância. Útil para reduzir dimensão e visualizar, mas os componentes deixam de ser as features originais.",
        ),
        (
            "rede neural",
            "Uma rede neural empilha transformações lineares e não lineares. Em tabelas pequenas, um baseline clássico costuma ser mais estável; em texto e imagem ela escala melhor.",
        ),
    ];
    for (needle, answer) in pairs {
        if question.contains(needle) {
            return Some(answer.into());
        }
    }
    None
}

fn suggest_features(root: &Path) -> Result<String> {
    let datasets = dataset::list_datasets(root)?;
    let Some(rel) = datasets.first() else {
        return Ok("Não há dataset no projeto para sugerir features.".into());
    };
    let profile = dataset::profile(root, rel)?;
    let corr = dataset::correlation(root, rel)?;
    let mut lines = vec![format!("Sugestões a partir de {rel}:")];
    for column in &profile.columns_profile {
        if column.null_ratio > 0.3 {
            lines.push(format!(
                "- {} tem muitos nulos; crie um indicador de ausência ou impute com mediana.",
                column.name
            ));
        }
        if column.dtype == "number" {
            lines.push(format!(
                "- {} pode entrar padronizada; avalie log se a distribuição for assimétrica.",
                column.name
            ));
        } else if column.unique <= 12 {
            lines.push(format!(
                "- {} é categórica com {} níveis; use one-hot ou target encoding só no treino.",
                column.name, column.unique
            ));
        }
    }
    if corr.columns.len() >= 2 {
        lines.push(
            "- Remova uma de cada par com correlação muito alta para reduzir redundância.".into(),
        );
    }
    Ok(lines.join("\n"))
}

pub fn project_brief(root: &Path) -> Result<Value> {
    Ok(json!({
        "files": collect_sources(root),
        "datasets": dataset::list_datasets(root).unwrap_or_default(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn analyzes_the_iris_sample() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/iris-classifier");
        let report = analyze_project(&root).unwrap();
        assert!(!report.summary.is_empty());
        let brief = project_brief(&root).unwrap();
        assert!(brief["datasets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item.as_str() == Some("data/iris.csv")));
    }
}
