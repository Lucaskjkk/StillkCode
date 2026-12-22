import { useEffect, useMemo, useRef, useState } from "react";
import Editor from "@monaco-editor/react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import {
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
  Bar,
  BarChart,
} from "recharts";
import { api, type FileNode, type Table } from "./api";

type View = "workspace" | "datasets" | "experiments" | "copilot" | "registry" | "pipelines";

const NAV: { id: View; label: string; hint: string }[] = [
  { id: "workspace", label: "Workspace", hint: "código, git, venv" },
  { id: "datasets", label: "Datasets", hint: "CSV, SQL, perfil" },
  { id: "experiments", label: "Experimentos", hint: "runs e métricas" },
  { id: "copilot", label: "Copilot", hint: "análise de ML" },
  { id: "registry", label: "Registry", hint: "versões de modelo" },
  { id: "pipelines", label: "Pipelines", hint: "treino e deploy" },
];

export default function App() {
  const [view, setView] = useState<View>("workspace");
  const [workspace, setWorkspace] = useState("");
  const [branch, setBranch] = useState("—");
  const [error, setError] = useState("");

  useEffect(() => {
    api<{ path: string }>("/api/workspace")
      .then((data) => setWorkspace(data.path))
      .catch((err: Error) => setError(err.message));
    api<{ branch: string }>("/api/git/status")
      .then((data) => setBranch(data.branch))
      .catch(() => undefined);
  }, [view]);

  return (
    <div className="shell">
      <aside className="rail">
        <div className="brand">
          <img src="/mark.svg" alt="" />
          <div>
            <strong>StillkCode</strong>
            <span>ADE para ML</span>
          </div>
        </div>
        <nav>
          {NAV.map((item) => (
            <button
              key={item.id}
              className={view === item.id ? "active" : ""}
              onClick={() => setView(item.id)}
            >
              <b>{item.label}</b>
              <small>{item.hint}</small>
            </button>
          ))}
        </nav>
        <p className="legal">
          ADE não oficial, com arquitetura inspirada no control plane open source T3 Code. Sem afiliação com T3 Tools, Inc.
        </p>
      </aside>
      <main className="stage">
        <header className="topbar">
          <div>
            <span className="muted">workspace</span>
            <strong>{workspace || "carregando…"}</strong>
          </div>
          <div className="pill">git {branch}</div>
        </header>
        {error ? <div className="banner">{error}</div> : null}
        {view === "workspace" ? <WorkspaceView onError={setError} /> : null}
        {view === "datasets" ? <DatasetView onError={setError} /> : null}
        {view === "experiments" ? <ExperimentView onError={setError} /> : null}
        {view === "copilot" ? <CopilotView onError={setError} /> : null}
        {view === "registry" ? <RegistryView onError={setError} /> : null}
        {view === "pipelines" ? <PipelineView onError={setError} /> : null}
      </main>
    </div>
  );
}

function WorkspaceView({ onError }: { onError: (value: string) => void }) {
  const [tree, setTree] = useState<FileNode | null>(null);
  const [openPath, setOpenPath] = useState("train.py");
  const [content, setContent] = useState("");
  const [language, setLanguage] = useState("python");
  const [git, setGit] = useState<{ branch: string; files: { path: string; status: string }[] } | null>(null);
  const [venv, setVenv] = useState<{ exists: boolean; python: string; packages: string[] } | null>(null);
  const [notebooks, setNotebooks] = useState<string[]>([]);
  const [notebook, setNotebook] = useState<{ path: string; cells: { index: number; cell_type: string; source: string; outputs: string[] }[] } | null>(null);
  const [commitMsg, setCommitMsg] = useState("atualiza experimento");
  const [pkg, setPkg] = useState("numpy");
  const [tab, setTab] = useState<"editor" | "notebook">("editor");

  async function refresh() {
    try {
      const [files, status, env, nbs] = await Promise.all([
        api<FileNode>("/api/files"),
        api<{ branch: string; files: { path: string; status: string }[] }>("/api/git/status"),
        api<{ exists: boolean; python: string; packages: string[] }>("/api/venv"),
        api<string[]>("/api/notebooks"),
      ]);
      setTree(files);
      setGit(status);
      setVenv(env);
      setNotebooks(nbs);
    } catch (err) {
      onError((err as Error).message);
    }
  }

  async function openFile(path: string) {
    try {
      if (path.endsWith(".ipynb")) {
        const nb = await api<typeof notebook>(`/api/notebooks/load?path=${encodeURIComponent(path)}`);
        setNotebook(nb);
        setTab("notebook");
        return;
      }
      const file = await api<{ path: string; content: string; language?: string }>(
        `/api/files/read?path=${encodeURIComponent(path)}`,
      );
      setOpenPath(file.path);
      setContent(file.content);
      setLanguage(file.language || "plaintext");
      setTab("editor");
    } catch (err) {
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    refresh();
    openFile("train.py");
  }, []);

  return (
    <section className="workspace">
      <div className="filepane">
        <div className="panehead">
          <h2>Projetos e arquivos</h2>
          <button onClick={() => refresh()}>Atualizar</button>
        </div>
        {tree ? <FileTree node={tree} onOpen={openFile} /> : <p className="muted">sem arquivos</p>}
        <div className="stack">
          <h3>Git</h3>
          <p className="muted">{git?.files.length ? `${git.files.length} alterações` : "árvore limpa"}</p>
          <input value={commitMsg} onChange={(e) => setCommitMsg(e.target.value)} />
          <button
            onClick={async () => {
              try {
                await api("/api/git/commit", { method: "POST", body: JSON.stringify({ message: commitMsg }) });
                await refresh();
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Commit
          </button>
        </div>
        <div className="stack">
          <h3>Ambiente Python</h3>
          <p className="muted">{venv?.exists ? venv.python : "venv ainda não criado"}</p>
          <button
            onClick={async () => {
              try {
                setVenv(await api("/api/venv", { method: "POST" }));
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Criar venv
          </button>
          <input value={pkg} onChange={(e) => setPkg(e.target.value)} />
          <button
            onClick={async () => {
              try {
                setVenv(
                  await api("/api/venv/install", {
                    method: "POST",
                    body: JSON.stringify({ packages: pkg.split(/\s+/).filter(Boolean) }),
                  }),
                );
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Instalar
          </button>
        </div>
      </div>
      <div className="editorpane">
        <div className="tabs">
          <button className={tab === "editor" ? "active" : ""} onClick={() => setTab("editor")}>
            {openPath}
          </button>
          <button className={tab === "notebook" ? "active" : ""} onClick={() => setTab("notebook")}>
            Notebooks
          </button>
          <button
            onClick={async () => {
              try {
                await api("/api/files/write", {
                  method: "POST",
                  body: JSON.stringify({ path: openPath, content }),
                });
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Salvar
          </button>
          <button
            onClick={async () => {
              try {
                await api("/api/train/sample", { method: "POST" });
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Treinar amostra
          </button>
        </div>
        {tab === "editor" ? (
          <Editor
            height="100%"
            theme="vs-dark"
            language={language === "python" || language === "r" || language === "julia" ? language : "plaintext"}
            value={content}
            onChange={(value) => setContent(value ?? "")}
            options={{ fontSize: 13, minimap: { enabled: false }, automaticLayout: true }}
          />
        ) : (
          <div className="notebook">
            <div className="row">
              {notebooks.map((path) => (
                <button key={path} onClick={() => openFile(path)}>
                  {path}
                </button>
              ))}
            </div>
            {notebook?.cells.map((cell) => (
              <article key={cell.index} className="cell">
                <header>
                  <span>{cell.cell_type}</span>
                  {cell.cell_type === "code" ? (
                    <button
                      onClick={async () => {
                        try {
                          await api("/api/notebooks/run", {
                            method: "POST",
                            body: JSON.stringify({ path: notebook.path, index: cell.index }),
                          });
                          await openFile(notebook.path);
                        } catch (err) {
                          onError((err as Error).message);
                        }
                      }}
                    >
                      Rodar célula
                    </button>
                  ) : null}
                </header>
                <pre>{cell.source}</pre>
                {cell.outputs.map((out, idx) => (
                  <pre key={idx} className="output">
                    {out}
                  </pre>
                ))}
              </article>
            ))}
          </div>
        )}
        <TerminalPane />
      </div>
    </section>
  );
}

function FileTree({ node, onOpen }: { node: FileNode; onOpen: (path: string) => void }) {
  if (node.kind === "file") {
    return (
      <button className="file" onClick={() => onOpen(node.path)}>
        {node.name}
      </button>
    );
  }
  return (
    <div className="tree">
      {node.path ? <div className="folder">{node.name}</div> : null}
      {node.children.map((child) => (
        <FileTree key={child.path || child.name} node={child} onOpen={onOpen} />
      ))}
    </div>
  );
}

function TerminalPane() {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!host.current) return;
    const term = new Terminal({
      convertEol: true,
      fontSize: 12,
      theme: { background: "#0c1412", foreground: "#d7efe6" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host.current);
    fit.fit();
    const protocol = location.protocol === "https:" ? "wss" : "ws";
    const socket = new WebSocket(`${protocol}://${location.host}/api/terminal`);
    socket.onmessage = (event) => term.write(String(event.data));
    term.onData((data) => {
      if (socket.readyState === WebSocket.OPEN) socket.send(data);
    });
    const onResize = () => fit.fit();
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      socket.close();
      term.dispose();
    };
  }, []);
  return (
    <div className="terminal">
      <div className="panehead">
        <h3>Terminal</h3>
      </div>
      <div ref={host} className="termhost" />
    </div>
  );
}

function DatasetView({ onError }: { onError: (value: string) => void }) {
  const [datasets, setDatasets] = useState<string[]>([]);
  const [selected, setSelected] = useState("");
  const [table, setTable] = useState<Table | null>(null);
  const [profile, setProfile] = useState<any>(null);
  const [corr, setCorr] = useState<any>(null);
  const [dist, setDist] = useState<any>(null);
  const [outliers, setOutliers] = useState<any[]>([]);
  const [column, setColumn] = useState("");
  const [engine, setEngine] = useState("postgres");
  const [url, setUrl] = useState("postgres://user:pass@localhost/db");
  const [query, setQuery] = useState("select * from iris limit 50");

  async function load(path: string) {
    setSelected(path);
    try {
      const [preview, prof, correlation, outlierRows] = await Promise.all([
        api<Table>(`/api/datasets/preview?path=${encodeURIComponent(path)}`),
        api<any>(`/api/datasets/profile?path=${encodeURIComponent(path)}`),
        api<any>(`/api/datasets/correlation?path=${encodeURIComponent(path)}`),
        api<any[]>(`/api/datasets/outliers?path=${encodeURIComponent(path)}`),
      ]);
      setTable(preview);
      setProfile(prof);
      setCorr(correlation);
      setOutliers(outlierRows);
      const first = preview.columns[0] || "";
      setColumn(first);
      if (first) {
        setDist(await api(`/api/datasets/distribution?path=${encodeURIComponent(path)}&column=${encodeURIComponent(first)}`));
      }
    } catch (err) {
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    api<string[]>("/api/datasets")
      .then((items) => {
        setDatasets(items);
        if (items[0]) load(items[0]);
      })
      .catch((err: Error) => onError(err.message));
  }, []);

  const hist = useMemo(() => {
    if (!dist?.bins?.length) return [];
    return dist.bins.map((bin: any) => ({
      name: bin.start.toFixed(1),
      count: bin.count,
    }));
  }, [dist]);

  return (
    <section className="page">
      <div className="toolbar">
        {datasets.map((path) => (
          <button key={path} className={selected === path ? "active" : ""} onClick={() => load(path)}>
            {path}
          </button>
        ))}
      </div>
      <div className="grid2">
        <article className="card">
          <h2>DataFrame</h2>
          {table ? <DataTable table={table} /> : <p className="muted">escolha um arquivo</p>}
        </article>
        <article className="card">
          <h2>Nulos e estatística</h2>
          {profile ? (
            <table>
              <thead>
                <tr>
                  <th>coluna</th>
                  <th>tipo</th>
                  <th>nulos</th>
                  <th>média</th>
                  <th>desvio</th>
                </tr>
              </thead>
              <tbody>
                {profile.columns_profile.map((col: any) => (
                  <tr key={col.name}>
                    <td>{col.name}</td>
                    <td>{col.dtype}</td>
                    <td>
                      {col.nulls} ({Math.round(col.null_ratio * 100)}%)
                    </td>
                    <td>{col.mean?.toFixed?.(3) ?? "—"}</td>
                    <td>{col.std?.toFixed?.(3) ?? "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : null}
        </article>
        <article className="card">
          <h2>Correlação</h2>
          {corr ? (
            <table>
              <thead>
                <tr>
                  <th></th>
                  {corr.columns.map((name: string) => (
                    <th key={name}>{name}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {corr.columns.map((row: string, i: number) => (
                  <tr key={row}>
                    <th>{row}</th>
                    {corr.values[i].map((value: number | null, j: number) => (
                      <td key={j} style={{ background: heat(value) }}>
                        {value == null ? "—" : value.toFixed(2)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          ) : null}
        </article>
        <article className="card">
          <h2>Distribuição e outliers</h2>
          <select
            value={column}
            onChange={async (event) => {
              const next = event.target.value;
              setColumn(next);
              setDist(
                await api(
                  `/api/datasets/distribution?path=${encodeURIComponent(selected)}&column=${encodeURIComponent(next)}`,
                ),
              );
            }}
          >
            {table?.columns.map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <div className="chart">
            <ResponsiveContainer width="100%" height={180}>
              <BarChart data={hist}>
                <CartesianGrid stroke="#234038" />
                <XAxis dataKey="name" stroke="#9bb8ae" />
                <YAxis stroke="#9bb8ae" />
                <Tooltip />
                <Bar dataKey="count" fill="#7ddec0" />
              </BarChart>
            </ResponsiveContainer>
          </div>
          <ul className="plain">
            {outliers.slice(0, 8).map((hit, idx) => (
              <li key={idx}>
                linha {hit.row} · {hit.column} = {hit.value} · {hit.method}
              </li>
            ))}
          </ul>
        </article>
      </div>
      <article className="card">
        <h2>PostgreSQL e MySQL</h2>
        <div className="row">
          <select value={engine} onChange={(e) => setEngine(e.target.value)}>
            <option value="postgres">PostgreSQL</option>
            <option value="mysql">MySQL</option>
          </select>
          <input value={url} onChange={(e) => setUrl(e.target.value)} />
        </div>
        <textarea value={query} onChange={(e) => setQuery(e.target.value)} />
        <button
          onClick={async () => {
            try {
              const result = await api<Table>("/api/sql/query", {
                method: "POST",
                body: JSON.stringify({ engine, url, query }),
              });
              setTable(result);
            } catch (err) {
              onError((err as Error).message);
            }
          }}
        >
          Executar leitura
        </button>
      </article>
    </section>
  );
}

function DataTable({ table }: { table: Table }) {
  return (
    <div className="scroll">
      <table>
        <thead>
          <tr>
            {table.columns.map((col) => (
              <th key={col}>{col}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {table.rows.slice(0, 40).map((row, idx) => (
            <tr key={idx}>
              {row.map((cell, cidx) => (
                <td key={cidx} className={cell == null ? "null" : ""}>
                  {cell ?? "null"}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function heat(value: number | null) {
  if (value == null) return "transparent";
  const alpha = Math.min(0.85, Math.abs(value));
  return value >= 0 ? `rgba(125, 222, 192, ${alpha})` : `rgba(240, 140, 120, ${alpha})`;
}

function ExperimentView({ onError }: { onError: (value: string) => void }) {
  const [runs, setRuns] = useState<any[]>([]);
  const [selected, setSelected] = useState<string[]>([]);

  async function refresh() {
    try {
      setRuns(await api("/api/runs"));
    } catch (err) {
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    refresh();
  }, []);

  const chart = useMemo(() => {
    const chosen = runs.filter((run) => selected.includes(run.id) || selected.length === 0).slice(0, 3);
    const steps = new Map<number, any>();
    for (const run of chosen) {
      for (const metric of run.metrics || []) {
        const row = steps.get(metric.step) || { step: metric.step };
        row[`${run.name}:${metric.key}`] = metric.value;
        steps.set(metric.step, row);
      }
    }
    return [...steps.values()].sort((a, b) => a.step - b.step);
  }, [runs, selected]);

  const keys = chart[0] ? Object.keys(chart[0]).filter((key) => key !== "step") : [];

  return (
    <section className="page">
      <div className="toolbar">
        <button onClick={() => refresh()}>Atualizar runs</button>
        <button
          onClick={async () => {
            try {
              await api("/api/train/sample", { method: "POST" });
              await refresh();
            } catch (err) {
              onError((err as Error).message);
            }
          }}
        >
          Novo treino
        </button>
      </div>
      <div className="grid2">
        <article className="card">
          <h2>Histórico</h2>
          {runs.map((run) => (
            <label key={run.id} className="run">
              <input
                type="checkbox"
                checked={selected.includes(run.id)}
                onChange={(event) => {
                  setSelected((prev) =>
                    event.target.checked ? [...prev, run.id] : prev.filter((id) => id !== run.id),
                  );
                }}
              />
              <div>
                <strong>{run.name}</strong>
                <small>
                  {run.status} · {Object.entries(run.params || {})
                    .map(([k, v]) => `${k}=${v}`)
                    .join(" · ")}
                </small>
              </div>
            </label>
          ))}
        </article>
        <article className="card">
          <h2>Loss e accuracy</h2>
          <div className="chart tall">
            <ResponsiveContainer width="100%" height={280}>
              <LineChart data={chart}>
                <CartesianGrid stroke="#234038" />
                <XAxis dataKey="step" stroke="#9bb8ae" />
                <YAxis stroke="#9bb8ae" />
                <Tooltip />
                <Legend />
                {keys.map((key, idx) => (
                  <Line
                    key={key}
                    type="monotone"
                    dataKey={key}
                    stroke={["#7ddec0", "#f0c36a", "#8eb6ff", "#f08c78"][idx % 4]}
                    dot={false}
                  />
                ))}
              </LineChart>
            </ResponsiveContainer>
          </div>
        </article>
      </div>
      <article className="card">
        <h2>Artefatos</h2>
        <ul className="plain">
          {runs.flatMap((run) =>
            (run.artifacts || []).map((artifact: any) => (
              <li key={artifact.id}>
                {run.name}: {artifact.name} → {artifact.path}
              </li>
            )),
          )}
        </ul>
      </article>
    </section>
  );
}

function CopilotView({ onError }: { onError: (value: string) => void }) {
  const [report, setReport] = useState<any>(null);
  const [question, setQuestion] = useState("explique random forest e procure data leakage");
  const [answer, setAnswer] = useState("");

  return (
    <section className="page">
      <div className="toolbar">
        <button
          onClick={async () => {
            try {
              setReport(await api("/api/copilot/analyze", { method: "POST" }));
            } catch (err) {
              onError((err as Error).message);
            }
          }}
        >
          Analisar projeto
        </button>
      </div>
      {report ? (
        <article className="card">
          <h2>{report.summary}</h2>
          {report.findings.map((finding: any, idx: number) => (
            <div key={idx} className={`finding ${finding.severity}`}>
              <strong>{finding.title}</strong>
              <p>{finding.detail}</p>
              <small>{finding.path}</small>
            </div>
          ))}
          <ul className="plain">
            {report.suggestions.map((item: string) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          {report.generated_pipeline ? <pre>{report.generated_pipeline}</pre> : null}
        </article>
      ) : (
        <p className="muted">O copilot lê o projeto, os datasets e o código de treino.</p>
      )}
      <article className="card">
        <h2>Perguntar</h2>
        <textarea value={question} onChange={(e) => setQuestion(e.target.value)} />
        <button
          onClick={async () => {
            try {
              const result = await api<{ answer: string }>("/api/copilot/ask", {
                method: "POST",
                body: JSON.stringify({ question }),
              });
              setAnswer(result.answer);
            } catch (err) {
              onError((err as Error).message);
            }
          }}
        >
          Enviar
        </button>
        {answer ? <pre>{answer}</pre> : null}
      </article>
    </section>
  );
}

function RegistryView({ onError }: { onError: (value: string) => void }) {
  const [models, setModels] = useState<any[]>([]);
  const [history, setHistory] = useState<any[]>([]);
  const [left, setLeft] = useState("");
  const [right, setRight] = useState("");

  async function refresh() {
    try {
      const list = await api<any[]>("/api/models");
      setModels(list);
      if (list[0]) {
        setHistory(await api(`/api/models/${list[0].id}/history`));
        const versions = list[0].versions || [];
        setLeft(String(versions[0]?.version ?? ""));
        setRight(String(versions[1]?.version ?? versions[0]?.version ?? ""));
      }
    } catch (err) {
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    refresh();
  }, []);

  const model = models[0];
  const versions = model?.versions ?? [];
  const leftVersion = left || String(versions[0]?.version ?? "");
  const rightVersion = right || String(versions[1]?.version ?? versions[0]?.version ?? "");
  const versionA = versions.find((item: any) => String(item.version) === leftVersion);
  const versionB = versions.find((item: any) => String(item.version) === rightVersion);

  return (
    <section className="page">
      <div className="toolbar">
        <button onClick={() => refresh()}>Atualizar registry</button>
      </div>
      {models.map((item) => (
        <article className="card" key={item.id}>
          <h2>
            {item.name} · {item.task}
          </h2>
          <table>
            <thead>
              <tr>
                <th>versão</th>
                <th>estágio</th>
                <th>métricas</th>
                <th>artefato</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {item.versions.map((version: any) => (
                <tr key={version.id}>
                  <td>v{version.version}</td>
                  <td>{version.stage}</td>
                  <td>{JSON.stringify(version.metrics)}</td>
                  <td>{version.artifact_path}</td>
                  <td>
                    <button
                      onClick={async () => {
                        await api(`/api/models/${item.id}/versions/${version.version}/stage`, {
                          method: "POST",
                          body: JSON.stringify({ stage: "production" }),
                        });
                        await refresh();
                      }}
                    >
                      Produção
                    </button>
                    <button
                      onClick={async () => {
                        await api(`/api/models/${item.id}/versions/${version.version}/export`, {
                          method: "POST",
                          body: JSON.stringify({ dest: `artifacts/${item.name}-v${version.version}.json` }),
                        });
                      }}
                    >
                      Exportar
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </article>
      ))}
      <article className="card">
        <h2>Comparar versões</h2>
        <div className="row">
          <input value={leftVersion} onChange={(e) => setLeft(e.target.value)} />
          <input value={rightVersion} onChange={(e) => setRight(e.target.value)} />
        </div>
        <div className="grid2">
          <pre>{JSON.stringify(versionA?.metrics ?? {}, null, 2)}</pre>
          <pre>{JSON.stringify(versionB?.metrics ?? {}, null, 2)}</pre>
        </div>
      </article>
      <article className="card">
        <h2>Histórico de alterações</h2>
        <ul className="plain">
          {history.map((event) => (
            <li key={event.id}>
              {event.created_at} · {event.action} · {event.detail}
            </li>
          ))}
        </ul>
      </article>
    </section>
  );
}

function PipelineView({ onError }: { onError: (value: string) => void }) {
  const [pipelines, setPipelines] = useState<any[]>([]);
  const [runs, setRuns] = useState<any[]>([]);
  const [deployments, setDeployments] = useState<any[]>([]);
  const [models, setModels] = useState<any[]>([]);
  const [log, setLog] = useState("");
  const [inferOut, setInferOut] = useState("");
  const [drift, setDrift] = useState<any>(null);
  const [features, setFeatures] = useState(
    '{"sepal_length":5.1,"sepal_width":3.5,"petal_length":1.4,"petal_width":0.2}',
  );

  async function refresh() {
    try {
      const [p, r, d, m] = await Promise.all([
        api<any[]>("/api/pipelines"),
        api<any[]>("/api/pipeline-runs"),
        api<any[]>("/api/deployments"),
        api<any[]>("/api/models"),
      ]);
      setPipelines(p);
      setRuns(r);
      setDeployments(d);
      setModels(m);
    } catch (err) {
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    refresh();
  }, []);

  return (
    <section className="page">
      <div className="grid2">
        <article className="card">
          <h2>Pipelines</h2>
          {pipelines.map((pipeline) => (
            <div key={pipeline.id} className="run">
              <div>
                <strong>{pipeline.name}</strong>
                <small>{pipeline.schedule || "manual"}</small>
              </div>
              <button
                onClick={async () => {
                  try {
                    const result = await api<{ log: string }>(`/api/pipelines/${pipeline.id}/run`, {
                      method: "POST",
                    });
                    setLog(result.log);
                    await refresh();
                  } catch (err) {
                    onError((err as Error).message);
                  }
                }}
              >
                Rodar
              </button>
            </div>
          ))}
          {log ? <pre>{log}</pre> : null}
        </article>
        <article className="card">
          <h2>Execuções</h2>
          <ul className="plain">
            {runs.map((run) => (
              <li key={run.id}>
                {run.status} · {run.started_at}
              </li>
            ))}
          </ul>
        </article>
        <article className="card">
          <h2>Deploy e inferência</h2>
          <button
            onClick={async () => {
              const model = models[0];
              const version = model?.versions?.[0];
              if (!model || !version) {
                onError("registre um modelo antes do deploy");
                return;
              }
              await api("/api/deployments", {
                method: "POST",
                body: JSON.stringify({
                  model_id: model.id,
                  version: version.version,
                  name: `${model.name}-api`,
                }),
              });
              await refresh();
            }}
          >
            Publicar última versão
          </button>
          <ul className="plain">
            {deployments.map((item) => (
              <li key={item.id}>
                {item.name} · {item.status}
              </li>
            ))}
          </ul>
          <textarea value={features} onChange={(e) => setFeatures(e.target.value)} />
          <button
            onClick={async () => {
              const deployment = deployments[0];
              if (!deployment) {
                onError("publique um modelo primeiro");
                return;
              }
              try {
                const result = await api(`/api/infer/${deployment.id}`, {
                  method: "POST",
                  body: features,
                });
                setInferOut(JSON.stringify(result, null, 2));
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Inferir
          </button>
          {inferOut ? <pre>{inferOut}</pre> : null}
        </article>
        <article className="card">
          <h2>Data drift</h2>
          <button
            onClick={async () => {
              try {
                const result = await api("/api/drift/check", {
                  method: "POST",
                  body: JSON.stringify({
                    deployment_id: deployments[0]?.id,
                    baseline: "data/iris.csv",
                    current: "data/iris-current.csv",
                  }),
                });
                setDrift(result);
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Comparar baseline e produção
          </button>
          {drift ? <pre>{JSON.stringify(drift, null, 2)}</pre> : null}
        </article>
      </div>
    </section>
  );
}
