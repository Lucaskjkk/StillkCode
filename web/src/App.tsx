import { useEffect, useMemo, useRef, useState } from "react";
import Editor from "@monaco-editor/react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import {
  ArrowUp,
  ChartNoAxesColumn,
  ChevronDown,
  ChevronRight,
  CircleCheck,
  FolderGit2,
  GitBranch,
  ListFilter,
  Mic,
  PanelLeft,
  PanelRight,
  Paperclip,
  Plus,
  Search,
  Settings,
  SquarePen,
  TerminalSquare,
} from "lucide-react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { api, type FileNode, type Table } from "./api";

type View = "copilot" | "workspace" | "datasets" | "experiments" | "registry" | "pipelines";

const THREADS: { id: View; project: string; title: string; hint: string }[] = [
  { id: "copilot", project: "iris-classifier", title: "Analisar leakage e features", hint: "main" },
  { id: "workspace", project: "iris-classifier", title: "Editar train.py e notebook", hint: "workspace" },
  { id: "datasets", project: "iris-classifier", title: "Explorar iris.csv e parquet", hint: "datasets" },
  { id: "experiments", project: "iris-classifier", title: "Comparar runs de softmax", hint: "experiments" },
  { id: "registry", project: "iris-classifier", title: "Versões do iris-logreg", hint: "registry" },
  { id: "pipelines", project: "iris-classifier", title: "Treino, deploy e drift", hint: "pipelines" },
];

export default function App() {
  const [view, setView] = useState<View>("copilot");
  const [workspace, setWorkspace] = useState("");
  const [branch, setBranch] = useState("main");
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [sidebar, setSidebar] = useState(() => window.innerWidth > 820);
  const [panel, setPanel] = useState(true);
  const [terminal, setTerminal] = useState(false);
  const [gitFiles, setGitFiles] = useState<{ path: string; status: string }[]>([]);
  const [commitOpen, setCommitOpen] = useState(false);
  const [changesOpen, setChangesOpen] = useState(false);
  const [commitMsg, setCommitMsg] = useState("atualiza experimento");

  async function refreshGit() {
    try {
      const data = await api<{ branch: string; files: { path: string; status: string }[] }>("/api/git/status");
      setBranch(data.branch);
      setGitFiles(data.files || []);
    } catch {
      undefined;
    }
  }

  useEffect(() => {
    api<{ path: string }>("/api/workspace")
      .then((data) => setWorkspace(data.path))
      .catch((err: Error) => setError(err.message));
    refreshGit();
  }, [view]);

  const threads = THREADS.filter((thread) =>
    `${thread.project} ${thread.title} ${thread.hint}`.toLowerCase().includes(query.toLowerCase()),
  );
  const current = THREADS.find((thread) => thread.id === view) ?? THREADS[0];
  const projectName = workspace.split(/[\\/]/).filter(Boolean).pop() || "iris-classifier";
  const added = gitFiles.filter((file) => /A|\?\?|added/i.test(file.status)).length;
  const removed = gitFiles.filter((file) => /D|deleted/i.test(file.status)).length;
  const changed = gitFiles.length;

  return (
    <div className={`app ${sidebar ? "" : "sidebar-collapsed"} ${panel ? "" : "panel-collapsed"}`}>
      <aside className="sidebar">
        <div className="sidebar-top">
          <div className="brand">
            <img src="/mark.svg" alt="" />
            <span>StillkCode</span>
          </div>
        </div>
        <label className="search">
          <Search size={14} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search" />
        </label>
        <div className="side-actions">
          <button className="icon-btn" title="Filtrar" onClick={() => setQuery("")}>
            <ListFilter size={15} />
          </button>
          <button className="icon-btn" title="Projetos" onClick={() => setView("workspace")}>
            <FolderGit2 size={15} />
          </button>
          <button className="icon-btn" title="Novo" onClick={() => setView("copilot")}>
            <SquarePen size={15} />
          </button>
        </div>
        <div className="side-scroll">
          {threads.map((thread) => (
            <button
              key={thread.id}
              className={`thread ${view === thread.id ? "active" : ""}`}
              onClick={() => setView(thread.id)}
            >
              <div className="thread-top">
                <span className="proj">
                  <i className="glyph">IR</i>
                  {thread.project}
                </span>
                <span>agora</span>
              </div>
              <strong>{thread.title}</strong>
              <div className="thread-bottom">
                <span>
                  <GitBranch size={12} />
                  {thread.hint}
                </span>
                <CircleCheck size={13} className="status-ok" />
              </div>
            </button>
          ))}
          <button className="section-label" type="button">
            <span>Settled</span>
            <span>0</span>
          </button>
        </div>
        <div className="sidebar-foot">
          <button className="icon-btn" title="Workspace" onClick={() => setView("workspace")}>
            <Settings size={15} />
          </button>
          <button className="icon-btn" title="Git" onClick={() => setPanel(true)}>
            <GitBranch size={15} />
          </button>
          <button className="icon-btn" title="Experimentos" onClick={() => setView("experiments")}>
            <ChartNoAxesColumn size={15} />
          </button>
        </div>
      </aside>

      <main className="stage">
        <header className="topbar">
          <div className="crumb">
            <button className="icon-btn" onClick={() => setSidebar((value) => !value)} title="Sidebar">
              <PanelLeft size={15} />
            </button>
            <span className="proj-ico">IR</span>
            <span>{projectName}</span>
            <span>/</span>
            <b>{current.title}</b>
          </div>
          <div className="top-actions">
            <button className={`icon-btn ${terminal ? "on" : ""}`} onClick={() => setTerminal((value) => !value)} title="Terminal">
              <TerminalSquare size={15} />
            </button>
            <button className={`icon-btn ${panel ? "on" : ""}`} onClick={() => setPanel((value) => !value)} title="Painel">
              <PanelRight size={15} />
            </button>
          </div>
        </header>
        {error ? <div className="banner">{error}</div> : null}
        <div className="canvas">
          {view === "copilot" ? <CopilotView onError={setError} /> : null}
          {view === "workspace" ? <WorkspaceView onError={setError} onGit={refreshGit} /> : null}
          {view === "datasets" ? <DatasetView onError={setError} /> : null}
          {view === "experiments" ? <ExperimentView onError={setError} /> : null}
          {view === "registry" ? <RegistryView onError={setError} /> : null}
          {view === "pipelines" ? <PipelineView onError={setError} /> : null}
        </div>
        {terminal ? <TerminalPane /> : null}
      </main>

      {panel ? (
        <aside className="panel">
          <div className="panel-card">
            <button className="panel-row" onClick={() => setView("workspace")}>
              <span className="label">
                <span className="proj-ico">IR</span>
                {projectName}
              </span>
              <FolderGit2 size={14} />
            </button>
            <button className="panel-row" onClick={() => setView("workspace")}>
              <span className="label">Open in editor</span>
              <span className="muted">train.py</span>
            </button>
            <button className="panel-row" onClick={() => setView("pipelines")}>
              <span className="label">
                <Plus size={14} />
                Add project script
              </span>
            </button>
          </div>
          <div className="panel-card">
            <div className="panel-row">
              <span className="label">
                <GitBranch size={13} /> {branch}
              </span>
              <ChevronDown size={14} />
            </div>
            <button className="panel-row" onClick={() => setCommitOpen((value) => !value)}>
              <span className="label">Commit, push & PR</span>
              {commitOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
            </button>
            {commitOpen ? (
              <div className="panel-form">
                <input value={commitMsg} onChange={(e) => setCommitMsg(e.target.value)} />
                <button
                  className="solid"
                  onClick={async () => {
                    try {
                      await api("/api/git/commit", { method: "POST", body: JSON.stringify({ message: commitMsg }) });
                      await refreshGit();
                    } catch (err) {
                      setError((err as Error).message);
                    }
                  }}
                >
                  Commit
                </button>
              </div>
            ) : null}
            <button className="panel-row" onClick={() => setChangesOpen((value) => !value)}>
              <span className="label" title={`Changes vs ${branch}`}>Changes</span>
              <span>
                <span className="plus">+{added || changed}</span> <span className="minus">-{removed}</span>
              </span>
            </button>
            {changesOpen ? (
              <div className="change-list">
                {gitFiles.length === 0 ? <div className="change-item">árvore limpa</div> : null}
                {gitFiles.map((file) => (
                  <div key={file.path} className="change-item">
                    <span>{file.path}</span>
                    <span>{file.status}</span>
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        </aside>
      ) : null}
    </div>
  );
}

function WorkspaceView({ onError, onGit }: { onError: (value: string) => void; onGit: () => void }) {
  const [tree, setTree] = useState<FileNode | null>(null);
  const [openPath, setOpenPath] = useState("train.py");
  const [content, setContent] = useState("");
  const [language, setLanguage] = useState("python");
  const [venv, setVenv] = useState<{ exists: boolean; python: string } | null>(null);
  const [notebooks, setNotebooks] = useState<string[]>([]);
  const [notebook, setNotebook] = useState<{ path: string; cells: { index: number; cell_type: string; source: string; outputs: string[] }[] } | null>(null);
  const [pkg, setPkg] = useState("numpy");
  const [tab, setTab] = useState<"editor" | "notebook">("editor");
  const tabRef = useRef(tab);
  tabRef.current = tab;

  async function refresh() {
    try {
      const [files, env, nbs] = await Promise.all([
        api<FileNode>("/api/files"),
        api<{ exists: boolean; python: string }>("/api/venv"),
        api<string[]>("/api/notebooks"),
      ]);
      setTree(files);
      setVenv(env);
      setNotebooks(nbs);
      onGit();
    } catch (err) {
      onError((err as Error).message);
    }
  }

  async function openFile(path: string, initial = false) {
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
      if (!initial || tabRef.current === "editor") setTab("editor");
    } catch (err) {
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    refresh();
    openFile("train.py", true);
  }, []);

  return (
    <section className="workspace">
      <div className="filepane">
        <div className="toolbar">
          <strong>Arquivos</strong>
          <button className="ghost" onClick={() => refresh()}>Atualizar</button>
        </div>
        {tree ? <FileTree node={tree} openPath={openPath} onOpen={openFile} /> : <p className="muted">sem arquivos</p>}
        <div className="venv-box">
          <p className="muted">{venv?.exists ? venv.python : "venv ainda não criado"}</p>
          <button className="ghost" onClick={async () => setVenv(await api("/api/venv", { method: "POST" }))}>Criar venv</button>
          <input value={pkg} onChange={(e) => setPkg(e.target.value)} />
          <button
            className="ghost"
            onClick={async () => {
              try {
                setVenv(await api("/api/venv/install", { method: "POST", body: JSON.stringify({ packages: pkg.split(/\s+/).filter(Boolean) }) }));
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
          <button className={`chip ${tab === "editor" ? "on" : ""}`} onClick={() => setTab("editor")}>{openPath}</button>
          <button
            className={`chip ${tab === "notebook" ? "on" : ""}`}
            onClick={() => {
              setTab("notebook");
              if (!notebook && notebooks[0]) openFile(notebooks[0]);
            }}
          >
            Notebooks
          </button>
          <button
            className="ghost"
            onClick={async () => {
              try {
                await api("/api/files/write", { method: "POST", body: JSON.stringify({ path: openPath, content }) });
              } catch (err) {
                onError((err as Error).message);
              }
            }}
          >
            Salvar
          </button>
          <button className="solid" onClick={async () => {
            try { await api("/api/train/sample", { method: "POST" }); } catch (err) { onError((err as Error).message); }
          }}>Treinar amostra</button>
        </div>
        {tab === "editor" ? (
          <Editor
            height="100%"
            theme="vs-dark"
            language={language === "python" || language === "r" ? language : "plaintext"}
            value={content}
            onChange={(value) => setContent(value ?? "")}
            options={{ fontSize: 13, minimap: { enabled: false }, automaticLayout: true, padding: { top: 12 } }}
          />
        ) : (
          <div className="notebook">
            <div className="row">
              {notebooks.map((path) => (
                <button key={path} className="chip" onClick={() => openFile(path)}>{path}</button>
              ))}
            </div>
            {notebook?.cells.map((cell) => (
              <article key={cell.index} className="cell">
                <header>
                  <span>{cell.cell_type}</span>
                  {cell.cell_type === "code" ? (
                    <button
                      className="ghost"
                      onClick={async () => {
                        try {
                          await api("/api/notebooks/run", { method: "POST", body: JSON.stringify({ path: notebook.path, index: cell.index }) });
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
                {cell.outputs.map((out, idx) => <pre key={idx}>{out}</pre>)}
              </article>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}

function FileTree({ node, openPath, onOpen }: { node: FileNode; openPath: string; onOpen: (path: string) => void }) {
  if (node.kind === "file") {
    return (
      <button className={`file ${openPath === node.path ? "on" : ""}`} onClick={() => onOpen(node.path)}>
        {node.name}
      </button>
    );
  }
  return (
    <div>
      {node.path ? <div className="folder">{node.name}</div> : null}
      {node.children.map((child) => (
        <FileTree key={child.path || child.name} node={child} openPath={openPath} onOpen={onOpen} />
      ))}
    </div>
  );
}

function TerminalPane() {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!host.current) return;
    const term = new Terminal({ convertEol: true, fontSize: 12, theme: { background: "#000000", foreground: "#f1f3f7" } });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host.current);
    fit.fit();
    const protocol = location.protocol === "https:" ? "wss" : "ws";
    const socket = new WebSocket(`${protocol}://${location.host}/api/terminal`);
    socket.onmessage = (event) => term.write(String(event.data));
    term.onData((data) => { if (socket.readyState === WebSocket.OPEN) socket.send(data); });
    const onResize = () => fit.fit();
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      socket.close();
      term.dispose();
    };
  }, []);
  return (
    <div className="terminal-drawer">
      <div className="tabs"><span className="muted">Terminal</span></div>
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
      if (first) setDist(await api(`/api/datasets/distribution?path=${encodeURIComponent(path)}&column=${encodeURIComponent(first)}`));
    } catch (err) {
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    api<string[]>("/api/datasets").then((items) => {
      setDatasets(items);
      if (items[0]) load(items[0]);
    }).catch((err: Error) => onError(err.message));
  }, []);

  const hist = useMemo(() => (dist?.bins || []).map((bin: any) => ({ name: bin.start.toFixed(1), count: bin.count })), [dist]);

  return (
    <section className="page">
      <div className="toolbar">
        {datasets.map((path) => (
          <button key={path} className={`chip ${selected === path ? "on" : ""}`} onClick={() => load(path)}>{path}</button>
        ))}
      </div>
      <div className="grid2">
        <article className="card"><h2>DataFrame</h2>{table ? <DataTable table={table} /> : null}</article>
        <article className="card">
          <h2>Nulos e estatística</h2>
          {profile ? (
            <table>
              <thead><tr><th>coluna</th><th>tipo</th><th>nulos</th><th>média</th><th>desvio</th></tr></thead>
              <tbody>
                {profile.columns_profile.map((col: any) => (
                  <tr key={col.name}>
                    <td>{col.name}</td><td>{col.dtype}</td>
                    <td>{col.nulls} ({Math.round(col.null_ratio * 100)}%)</td>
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
              <thead><tr><th></th>{corr.columns.map((name: string) => <th key={name}>{name}</th>)}</tr></thead>
              <tbody>
                {corr.columns.map((row: string, i: number) => (
                  <tr key={row}>
                    <th>{row}</th>
                    {corr.values[i].map((value: number | null, j: number) => (
                      <td key={j}>{value == null ? "—" : value.toFixed(2)}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          ) : null}
        </article>
        <article className="card">
          <h2>Distribuição e outliers</h2>
          <select value={column} onChange={async (event) => {
            const next = event.target.value;
            setColumn(next);
            setDist(await api(`/api/datasets/distribution?path=${encodeURIComponent(selected)}&column=${encodeURIComponent(next)}`));
          }}>
            {table?.columns.map((name) => <option key={name}>{name}</option>)}
          </select>
          <div className="chart">
            <ResponsiveContainer width="100%" height={180}>
              <BarChart data={hist}>
                <CartesianGrid stroke="#222" />
                <XAxis dataKey="name" stroke="#8f8f8f" />
                <YAxis stroke="#8f8f8f" />
                <Tooltip />
                <Bar dataKey="count" fill="#6d8cff" />
              </BarChart>
            </ResponsiveContainer>
          </div>
          <ul className="plain">
            {outliers.slice(0, 8).map((hit, idx) => <li key={idx}>linha {hit.row} · {hit.column} = {hit.value}</li>)}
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
        <textarea className="field" value={query} onChange={(e) => setQuery(e.target.value)} />
        <button className="solid" onClick={async () => {
          try { setTable(await api<Table>("/api/sql/query", { method: "POST", body: JSON.stringify({ engine, url, query }) })); }
          catch (err) { onError((err as Error).message); }
        }}>Executar leitura</button>
      </article>
    </section>
  );
}

function DataTable({ table }: { table: Table }) {
  return (
    <div className="scroll">
      <table>
        <thead><tr>{table.columns.map((col) => <th key={col}>{col}</th>)}</tr></thead>
        <tbody>
          {table.rows.slice(0, 40).map((row, idx) => (
            <tr key={idx}>{row.map((cell, cidx) => <td key={cidx} className={cell == null ? "null" : ""}>{cell ?? "null"}</td>)}</tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function ExperimentView({ onError }: { onError: (value: string) => void }) {
  const [runs, setRuns] = useState<any[]>([]);
  async function refresh() {
    try { setRuns(await api("/api/runs")); } catch (err) { onError((err as Error).message); }
  }
  useEffect(() => { refresh(); }, []);
  const chart = useMemo(() => {
    const steps = new Map<number, any>();
    for (const run of runs.slice(0, 3)) {
      for (const metric of run.metrics || []) {
        const row = steps.get(metric.step) || { step: metric.step };
        row[`${run.name}:${metric.key}`] = metric.value;
        steps.set(metric.step, row);
      }
    }
    return [...steps.values()].sort((a, b) => a.step - b.step);
  }, [runs]);
  const keys = chart[0] ? Object.keys(chart[0]).filter((key) => key !== "step") : [];
  return (
    <section className="page">
      <div className="toolbar">
        <button className="ghost" onClick={() => refresh()}>Atualizar runs</button>
        <button className="solid" onClick={async () => { try { await api("/api/train/sample", { method: "POST" }); await refresh(); } catch (err) { onError((err as Error).message); } }}>Novo treino</button>
      </div>
      <div className="grid2">
        <article className="card">
          <h2>Histórico</h2>
          {runs.map((run) => (
            <div key={run.id} className="runline">
              <div>
                <strong>{run.name}</strong>
                <div className="muted">{run.status}</div>
              </div>
            </div>
          ))}
        </article>
        <article className="card">
          <h2>Loss e accuracy</h2>
          <div className="chart tall">
            <ResponsiveContainer width="100%" height={280}>
              <LineChart data={chart}>
                <CartesianGrid stroke="#222" />
                <XAxis dataKey="step" stroke="#8f8f8f" />
                <YAxis stroke="#8f8f8f" />
                <Tooltip />
                <Legend />
                {keys.map((key, idx) => <Line key={key} type="monotone" dataKey={key} stroke={["#6d8cff", "#fbbf24", "#34d399", "#f87171"][idx % 4]} dot={false} />)}
              </LineChart>
            </ResponsiveContainer>
          </div>
        </article>
      </div>
    </section>
  );
}

function CopilotView({ onError }: { onError: (value: string) => void }) {
  const [report, setReport] = useState<any>(null);
  const [question, setQuestion] = useState("");
  const [messages, setMessages] = useState<{ role: "user" | "assistant"; text: string }[]>([
    { role: "assistant", text: "Posso analisar o projeto, explicar algoritmos, procurar data leakage e sugerir um pipeline." },
  ]);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [messages, report]);

  async function analyze() {
    try {
      const next = await api<any>("/api/copilot/analyze", { method: "POST" });
      setReport(next);
      setMessages((prev) => [...prev, { role: "assistant", text: next.summary }]);
    } catch (err) {
      onError((err as Error).message);
    }
  }

  async function send() {
    const text = question.trim();
    if (!text) return;
    setQuestion("");
    setMessages((prev) => [...prev, { role: "user", text }]);
    try {
      const result = await api<{ answer: string }>("/api/copilot/ask", { method: "POST", body: JSON.stringify({ question: text }) });
      setMessages((prev) => [...prev, { role: "assistant", text: result.answer }]);
    } catch (err) {
      onError((err as Error).message);
    }
  }

  return (
    <div className="chat-stage">
      <div className="chat-scroll">
        <div className="chat">
          <div className="work">Stillk Copilot · análise local do projeto</div>
          {messages.map((message, idx) =>
            message.role === "user" ? (
              <div key={idx} className="bubble-user">{message.text}</div>
            ) : (
              <div key={idx} className="assistant">{message.text}</div>
            ),
          )}
          {report ? (
            <div className="assistant">
              {report.findings.map((finding: any, idx: number) => (
                <div key={idx} className={`finding ${finding.severity}`}>
                  <strong>{finding.title}</strong>
                  <p>{finding.detail}</p>
                </div>
              ))}
            </div>
          ) : null}
          <div ref={end} />
        </div>
      </div>
      <div className="composer-dock">
        <div className="composer">
          <textarea
            value={question}
            placeholder="Ask anything. @ files, $ skills, / commands"
            rows={2}
            onChange={(e) => setQuestion(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); } }}
          />
          <div className="composer-bar">
            <div className="composer-left">
              <button className="icon-btn" title="Analisar projeto" onClick={() => analyze()}><Paperclip size={15} /></button>
            </div>
            <div className="composer-right">
              <button className="model-pill" type="button">Stillk Copilot</button>
              <button className="icon-btn" title="Voz" type="button"><Mic size={15} /></button>
              <button className={`send ${question.trim() ? "ready" : ""}`} onClick={() => send()}><ArrowUp size={15} /></button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

function RegistryView({ onError }: { onError: (value: string) => void }) {
  const [models, setModels] = useState<any[]>([]);
  const [history, setHistory] = useState<any[]>([]);
  async function refresh() {
    try {
      const list = await api<any[]>("/api/models");
      setModels(list);
      if (list[0]) setHistory(await api(`/api/models/${list[0].id}/history`));
    } catch (err) {
      onError((err as Error).message);
    }
  }
  useEffect(() => { refresh(); }, []);
  const model = models[0];
  const versions = model?.versions ?? [];
  return (
    <section className="page">
      <button className="ghost" onClick={() => refresh()}>Atualizar registry</button>
      {models.map((item) => (
        <article className="card" key={item.id}>
          <h2>{item.name} · {item.task}</h2>
          <table>
            <thead><tr><th>versão</th><th>estágio</th><th>métricas</th><th>artefato</th><th></th></tr></thead>
            <tbody>
              {item.versions.map((version: any) => (
                <tr key={version.id}>
                  <td>v{version.version}</td>
                  <td>{version.stage}</td>
                  <td>{JSON.stringify(version.metrics)}</td>
                  <td>{version.artifact_path}</td>
                  <td>
                    <button className="ghost" onClick={async () => { await api(`/api/models/${item.id}/versions/${version.version}/stage`, { method: "POST", body: JSON.stringify({ stage: "production" }) }); await refresh(); }}>Produção</button>
                    <button className="ghost" onClick={async () => { await api(`/api/models/${item.id}/versions/${version.version}/export`, { method: "POST", body: JSON.stringify({ dest: `artifacts/${item.name}-v${version.version}.json` }) }); }}>Exportar</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </article>
      ))}
      <article className="card">
        <h2>Comparar versões</h2>
        <div className="grid2">
          <pre>{JSON.stringify(versions[0]?.metrics ?? {}, null, 2)}</pre>
          <pre>{JSON.stringify(versions[1]?.metrics ?? versions[0]?.metrics ?? {}, null, 2)}</pre>
        </div>
      </article>
      <article className="card">
        <h2>Histórico de alterações</h2>
        <ul className="plain">{history.map((event) => <li key={event.id}>{event.action} · {event.detail}</li>)}</ul>
      </article>
    </section>
  );
}

function PipelineView({ onError }: { onError: (value: string) => void }) {
  const [pipelines, setPipelines] = useState<any[]>([]);
  const [deployments, setDeployments] = useState<any[]>([]);
  const [models, setModels] = useState<any[]>([]);
  const [log, setLog] = useState("");
  const [inferOut, setInferOut] = useState("");
  const [drift, setDrift] = useState<any>(null);
  const [features, setFeatures] = useState('{"sepal_length":5.1,"sepal_width":3.5,"petal_length":1.4,"petal_width":0.2}');

  async function refresh() {
    try {
      const [p, d, m] = await Promise.all([api<any[]>("/api/pipelines"), api<any[]>("/api/deployments"), api<any[]>("/api/models")]);
      setPipelines(p); setDeployments(d); setModels(m);
    } catch (err) { onError((err as Error).message); }
  }
  useEffect(() => { refresh(); }, []);

  return (
    <section className="page">
      <div className="grid2">
        <article className="card">
          <h2>Pipelines</h2>
          {pipelines.map((pipeline) => (
            <div key={pipeline.id} className="runline">
              <div><strong>{pipeline.name}</strong><div className="muted">{pipeline.schedule || "manual"}</div></div>
              <button className="solid" onClick={async () => {
                try {
                  const result = await api<{ log: string }>(`/api/pipelines/${pipeline.id}/run`, { method: "POST" });
                  setLog(result.log);
                  await refresh();
                } catch (err) { onError((err as Error).message); }
              }}>Rodar</button>
            </div>
          ))}
          {log ? <pre>{log}</pre> : null}
        </article>
        <article className="card">
          <h2>Deploy e inferência</h2>
          <button className="solid" onClick={async () => {
            const model = models[0];
            const version = model?.versions?.[0];
            if (!model || !version) { onError("registre um modelo antes do deploy"); return; }
            await api("/api/deployments", { method: "POST", body: JSON.stringify({ model_id: model.id, version: version.version, name: `${model.name}-api` }) });
            await refresh();
          }}>Publicar última versão</button>
          <ul className="plain">{deployments.map((item) => <li key={item.id}>{item.name} · {item.status}</li>)}</ul>
          <textarea className="field" value={features} onChange={(e) => setFeatures(e.target.value)} />
          <button className="ghost" onClick={async () => {
            const deployment = deployments[0];
            if (!deployment) { onError("publique um modelo primeiro"); return; }
            try { setInferOut(JSON.stringify(await api(`/api/infer/${deployment.id}`, { method: "POST", body: features }), null, 2)); }
            catch (err) { onError((err as Error).message); }
          }}>Inferir</button>
          {inferOut ? <pre>{inferOut}</pre> : null}
        </article>
        <article className="card">
          <h2>Data drift</h2>
          <button className="ghost" onClick={async () => {
            try {
              setDrift(await api("/api/drift/check", { method: "POST", body: JSON.stringify({ deployment_id: deployments[0]?.id, baseline: "data/iris.csv", current: "data/iris-current.csv" }) }));
            } catch (err) { onError((err as Error).message); }
          }}>Comparar baseline e produção</button>
          {drift ? <pre>{JSON.stringify(drift, null, 2)}</pre> : null}
        </article>
      </div>
    </section>
  );
}
