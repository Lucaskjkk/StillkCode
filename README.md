# StillkCode

ADE open source para machine learning. O motor do sistema é Rust; a interface é TypeScript. O produto instalável é um app desktop.

O arquivo [llms.txt](./llms.txt) descreve o projeto para assistentes e agentes.

StillkCode é um projeto independente. A ideia de ADE — um servidor dono do workspace, com clientes que controlam arquivos, terminal e Git — segue o modelo publicado pelo [T3 Code](https://github.com/pingdotgg/t3code). Este repositório não é afiliado nem endossado por T3 Tools, Inc. Veja [NOTICE.md](./NOTICE.md).

## Módulos

1. **ML Workspace** — editor, projetos, terminal, notebooks, venv Python e Git.
2. **Dataset Explorer** — CSV, Parquet, JSON, PostgreSQL, MySQL, nulos, correlação, distribuição e outliers.
3. **Experiment Tracking** — runs, hiperparâmetros, métricas, comparação e artefatos.
4. **AI Copilot** — análise do projeto, algoritmos, features, leakage, pipelines e erros de treino.
5. **Model Registry** — versões, métricas, comparação, exportação e histórico.
6. **Pipeline & Deployment** — pipelines, agenda, inferência e data drift.

## Instalar o app

Baixe o instalador da [última release](https://github.com/Lucaskjkk/StillkCode/releases/latest):

- macOS: `StillkCode_*.dmg`
- Windows: `StillkCode_*-setup.exe`
- Linux: `.AppImage` ou `.deb`

Requisitos de uso: Python 3.12+ e Git no PATH.

O app abre uma janela própria, sobe o motor local e usa `~/.stillkcode` para dados. Na primeira execução, o workspace inicial recebe a amostra `iris-classifier`.

## Desenvolver

Requisitos: Rust estável, Node.js 22+, Python 3.12+ e Git.

```bash
npm install
npm --prefix web install
npm --prefix web run build
cargo run -p stillk-server -- --workspace samples/iris-classifier --web web/dist
```

Servidor local: `http://127.0.0.1:7420`.

App desktop em desenvolvimento:

```bash
npm install
npm --prefix web install
npm run desktop
```

Gerar o instalador desta máquina:

```bash
npm run desktop:build
```

Os artefatos saem em `target/release/bundle`.

Em desenvolvimento web:

```bash
cargo run -p stillk-server -- --workspace samples/iris-classifier
cd web && npm run dev
```

O cliente de tracking está em `sdk/python/stillk`. Ele não é publicado no PyPI; use-o a partir do repositório.

```python
import sys
sys.path.append("sdk/python")
from stillk import Stillk

client = Stillk()
print(client.experiments())          # lista experimentos
print(client.runs())                 # lista todos os runs
print(client.runs(experiment_id))    # lista os runs de um experimento
```

Além desses helpers de listagem, o cliente cria experimentos, inicia runs, lê um run, registra parâmetros, métricas e artefatos e finaliza o run com notas opcionais. Também lista modelos, cria um modelo, lê o histórico, registra uma versão e move o estágio.

No registro de modelos, o estágio de uma versão aceita apenas `staging`, `production` e `archived`. A interface oferece as três ações em cada versão. A comparação aceita quaisquer duas versões do modelo selecionado, o histórico mostra o horário de cada evento em uma linha, e as notas da versão aparecem em uma coluna própria na tabela e nos cartões de comparação. Os cartões de comparação mostram as métricas com três casas decimais.

A lista de treinos mostra as notas de cada run em uma linha. Em janelas estreitas, abrir um projeto, as configurações, os pull requests ou as issues fecha a barra lateral sobreposta. As páginas de pull requests e issues mostram o horário de cada item. A consulta SQL do explorador de dados mostra o resultado no próprio cartão, sem substituir a pré-visualização do dataset.

A amostra `samples/iris-classifier/train.py` usa o cliente Python quando `sdk/python` está no caminho. Se o cliente não estiver disponível, o script continua registrando o treino pela API HTTP local.

## Caminhos do workspace

A API de arquivos, datasets, notebooks e artefatos resolve caminhos em relação à pasta do projeto aberto. Uma barra inicial é removida: `/data/iris.csv` aponta para `data/iris.csv` dentro do workspace. Caminhos com `..`, letra de unidade (`C:/...`) ou UNC continuam recusados, para o motor não sair do projeto.

## Testes

```bash
cargo fmt --all -- --check
cargo clippy -p stillk-engine -p stillk-server --all-targets -- -D warnings
cargo test -p stillk-engine -p stillk-server
npm --prefix web run build
python -m unittest discover -s sdk/python -p "test_*.py"
```

O workflow de CI em `.github/workflows/ci.yml` executa esses passos em cada pull request.
