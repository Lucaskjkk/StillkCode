# StillkCode

ADE open source para machine learning. O motor do sistema é Rust; a interface é TypeScript.

StillkCode é um projeto independente. A ideia de ADE — um servidor dono do workspace, com clientes que controlam arquivos, terminal e Git — segue o modelo publicado pelo [T3 Code](https://github.com/pingdotgg/t3code). Este repositório não é afiliado nem endossado por T3 Tools, Inc. Veja [NOTICE.md](./NOTICE.md).

## Módulos

1. **ML Workspace** — editor, projetos, terminal, notebooks, venv Python e Git.
2. **Dataset Explorer** — CSV, Parquet, JSON, PostgreSQL, MySQL, nulos, correlação, distribuição e outliers.
3. **Experiment Tracking** — runs, hiperparâmetros, métricas, comparação e artefatos.
4. **AI Copilot** — análise do projeto, algoritmos, features, leakage, pipelines e erros de treino.
5. **Model Registry** — versões, métricas, comparação, exportação e histórico.
6. **Pipeline & Deployment** — pipelines, agenda, inferência e data drift.

## Rodar

Requisitos: Rust estável, Node.js 22+, Python 3.12+ e Git.

```bash
cd web
npm install
npm run build
cd ..
cargo run -p stillk-server -- --workspace samples/iris-classifier --web web/dist
```

Abra `http://127.0.0.1:7420`.

Em desenvolvimento:

```bash
cargo run -p stillk-server -- --workspace samples/iris-classifier
cd web && npm run dev
```

O cliente de tracking está em `sdk/python/stillk.py`.

## Testes

```bash
cargo test -p stillk-engine
```
