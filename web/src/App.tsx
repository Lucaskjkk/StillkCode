import { useEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";
import Editor from "@monaco-editor/react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import {
  ArrowUp,
  CircleDot,
  FolderGit2,
  GitPullRequest,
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
import { ProviderLogo, RepoLogo } from "./logos";

type View = "chat" | "workspace" | "datasets" | "experiments" | "registry" | "pipelines" | "providers" | "pulls" | "issues";
type RepoActivity = {
  id: string;
  title: string;
  number: number;
  state: string;
  url: string;
  repo: string;
  host: string;
  kind: string;
  author: string;
  updated_at: string;
};
type ProviderUsage = { id: string; kind: string; name: string; tokens: number; percent: number };
type Mode = "project" | "training" | "dataset";
type PanelTab = "browser" | "terminal" | "files" | "diff" | "pull" | "linked" | "device" | "agents" | "sidechat";
type ChatItem = { id: string; title: string; mode: Mode; model: string; updated_at: string };
type ChatMessage = { id?: string; role: "user" | "assistant"; text: string };
type ProviderItem = {
  id: string;
  kind: string;
  name: string;
  base_url: string;
  model: string;
  protocol: string;
  has_key: boolean;
  active: boolean;
  enabled: boolean;
};
type RepoHost = { id: string; kind: string; name: string; base_url: string; account: string; has_token: boolean };
type RemoteRepo = { name: string; full_name: string; clone_url: string; private: boolean };

const NO_PROVIDER = "Conecte um provedor";

function connectedProvidersOf(providers: ProviderItem[]) {
  return providers.filter((item) => item.enabled);
}

function chatAgentLabel(providers: ProviderItem[], model: string) {
  const connected = connectedProvidersOf(providers);
  if (connected.length === 0) return NO_PROVIDER;
  if (connected.some((item) => item.name === model)) return model;
  return (connected.find((item) => item.active) || connected[0]).name;
}

const MODES: Record<Mode, { label: string; hint: string; placeholder: string; suggestions: string[] }> = {
  project: {
    label: "Projeto",
    hint: "Abrir código, Git e ambiente",
    placeholder: "Pergunte sobre o projeto, arquivos ou Git",
    suggestions: ["Onde está o train.py?", "Como crio o venv?", "Quais arquivos mudaram?"],
  },
  training: {
    label: "Treinamento",
    hint: "Runs, métricas e modelo",
    placeholder: "Pergunte sobre treino, loss ou o modelo",
    suggestions: ["Treine a amostra e mostre a accuracy", "Compare os últimos runs", "Explique a loss deste treino"],
  },
  dataset: {
    label: "Dataset",
    hint: "Tabelas, nulos e outliers",
    placeholder: "Pergunte sobre colunas, nulos ou outliers",
    suggestions: ["Qual o perfil do iris.csv?", "Onde estão os outliers?", "Mostre a correlação das features"],
  },
};

export default function App() {
  const [view, setView] = useState<View>("chat");
  const [mode, setMode] = useState<Mode>("project");
  const [projectOpen, setProjectOpen] = useState(() => sessionStorage.getItem("stillk.project") === "1");
  const [workspace, setWorkspace] = useState("");
  const [branch, setBranch] = useState("sem-git");
  const [remote, setRemote] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [sidebar, setSidebar] = useState(() => window.innerWidth > 820);
  const [panel, setPanel] = useState(() => window.innerWidth > 820);
  const [sidebarWidth, setSidebarWidth] = useState(() => clampSidebar(readStoredWidth("stillk.sidebarWidth", SIDEBAR_DEFAULT, SIDEBAR_MIN, SIDEBAR_MAX), window.innerWidth > 820 ? PANEL_DEFAULT : 0));
  const [panelWidth, setPanelWidth] = useState(() => clampPanel(readStoredWidth("stillk.panelWidth", PANEL_DEFAULT, PANEL_MIN, PANEL_MAX), window.innerWidth > 820 ? SIDEBAR_DEFAULT : 0));
  const [resizing, setResizing] = useState<"sidebar" | "panel" | null>(null);
  const [terminal, setTerminal] = useState(false);
  const [gitFiles, setGitFiles] = useState<{ path: string; status: string }[]>([]);
  const [gitLog, setGitLog] = useState<{ hash: string; subject: string }[]>([]);
  const [commitMsg, setCommitMsg] = useState("atualiza experimento");
  const [panelTab, setPanelTab] = useState<PanelTab>("diff");
  const [panelMenu, setPanelMenu] = useState(false);
  const [repoPopup, setRepoPopup] = useState(false);
  const [activityTick, setActivityTick] = useState(0);
  const [openedFile, setOpenedFile] = useState("train.py");
  const [chats, setChats] = useState<ChatItem[]>([]);
  const [chatId, setChatId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [model, setModel] = useState("Conecte um provedor");
  const [models, setModels] = useState<any[]>([]);
  const [runs, setRuns] = useState<any[]>([]);
  const [channels, setChannels] = useState<any[]>([]);
  const [channelKind, setChannelKind] = useState("terminal");
  const [channelName, setChannelName] = useState("Terminal local");
  const [channelDetail, setChannelDetail] = useState("");
  const [busy, setBusy] = useState(false);
  const [providers, setProviders] = useState<ProviderItem[]>([]);
  const [usage, setUsage] = useState<ProviderUsage[]>([]);

  async function refreshGit() {
    if (!projectOpen) return;
    try {
      const data = await api<{ branch: string; files: { path: string; status: string }[]; remote?: string | null }>("/api/git/status");
      setBranch(data.branch);
      setGitFiles(data.files || []);
      setRemote(data.remote ?? null);
      setGitLog(await api("/api/git/log"));
    } catch (err) {
      setError((err as Error).message);
    }
  }

  async function refreshProviders() {
    try {
      setProviders(await api<ProviderItem[]>("/api/providers"));
      setUsage(await api<ProviderUsage[]>("/api/providers/usage"));
    } catch (err) {
      setError((err as Error).message);
    }
  }

  async function refreshChats() {
    try {
      setChats(await api<ChatItem[]>("/api/chats"));
    } catch (err) {
      setError((err as Error).message);
    }
  }

  async function refreshSide() {
    if (!projectOpen) return;
    try {
      const [modelList, runList, channelList] = await Promise.all([
        api<any[]>("/api/models"),
        api<any[]>("/api/runs"),
        api<any[]>("/api/channels"),
      ]);
      setModels(modelList);
      setRuns(runList);
      setChannels(channelList);
    } catch (err) {
      setError((err as Error).message);
    }
  }

  useEffect(() => {
    setModel((current) => chatAgentLabel(providers, current));
  }, [providers]);

  useEffect(() => {
    refreshChats();
    refreshProviders();
    if (sessionStorage.getItem("stillk.project") === "1") {
      api<{ path: string }>("/api/workspace")
        .then((data) => setWorkspace(data.path))
        .catch((err: Error) => setError(err.message));
    }
  }, []);

  useEffect(() => {
    if (!projectOpen) return;
    refreshGit();
    refreshSide();
  }, [projectOpen, view, panelTab]);

  useEffect(() => {
    localStorage.setItem("stillk.sidebarWidth", String(sidebarWidth));
    localStorage.setItem("stillk.panelWidth", String(panelWidth));
  }, [sidebarWidth, panelWidth]);

  const panelAllowed = view === "chat" && mode === "project";
  const panelOpen = panel && panelAllowed;

  useEffect(() => {
    const onWindowResize = () => {
      setSidebarWidth((width) => clampSidebar(width, panelOpen ? panelWidth : 0));
      setPanelWidth((width) => clampPanel(width, sidebar ? sidebarWidth : 0));
    };
    window.addEventListener("resize", onWindowResize);
    return () => window.removeEventListener("resize", onWindowResize);
  }, [panelOpen, sidebar, panelWidth, sidebarWidth]);

  const visibleChats = chats.filter((chat) =>
    `${chat.title} ${chat.mode} ${chat.model}`.toLowerCase().includes(query.toLowerCase()),
  );
  const projectName = workspace.split(/[\\/]/).filter(Boolean).pop() || "projeto";
  const added = gitFiles.filter((file) => /A|\?\?|added/i.test(file.status)).length;
  const removed = gitFiles.filter((file) => /D|deleted/i.test(file.status)).length;
  const modeInfo = MODES[mode];
  const latestRun = runs[0];
  const latestAccuracy = [...(latestRun?.metrics || [])].reverse().find((metric: any) => metric.key === "accuracy")?.value;
  const connectedProviders = connectedProvidersOf(providers);
  const canChat = connectedProviders.length > 0;
  const modelChoices = canChat ? connectedProviders.map((item) => item.name) : [NO_PROVIDER];
  const agentLabel = chatAgentLabel(providers, model);

  async function markOpened(path: string) {
    setWorkspace(path);
    const git = await api<{ branch: string; files: { path: string; status: string }[]; remote?: string | null }>("/api/git/status");
    setBranch(git.branch);
    setGitFiles(git.files || []);
    setRemote(git.remote ?? null);
    setProjectOpen(true);
    sessionStorage.setItem("stillk.project", "1");
    setPanel(true);
    setError("");
    setRepoPopup(false);
  }

  async function openFolderPath(path: string) {
    const opened = await api<{ path: string }>("/api/workspace", { method: "POST", body: JSON.stringify({ path }) });
    await markOpened(opened.path);
    setView(mode === "training" ? "experiments" : mode === "dataset" ? "datasets" : "chat");
  }

  async function openFilePath(path: string) {
    const opened = await api<{ path: string; file: string }>("/api/open/file", { method: "POST", body: JSON.stringify({ path }) });
    setOpenedFile(opened.file);
    await markOpened(opened.path);
    setView(mode === "training" ? "experiments" : mode === "dataset" ? "datasets" : "workspace");
  }

  async function pickLocal(kind: "file" | "folder") {
    try {
      const picked = await api<{ path?: string; cancelled?: boolean }>(kind === "file" ? "/api/dialog/file" : "/api/dialog/folder", { method: "POST" });
      if (picked.cancelled || !picked.path) return;
      if (kind === "folder") await openFolderPath(picked.path);
      else await openFilePath(picked.path);
    } catch (err) {
      setError((err as Error).message);
    }
  }

  async function connectRepo(url: string, hostId?: string) {
    try {
      const opened = await api<{ path: string }>("/api/repos/connect", {
        method: "POST",
        body: JSON.stringify({ url, host_id: hostId }),
      });
      await markOpened(opened.path);
      setView(mode === "training" ? "experiments" : mode === "dataset" ? "datasets" : "chat");
    } catch (err) {
      setError((err as Error).message);
    }
  }

  function chooseMode(next: Mode) {
    setMode(next);
    setView("chat");
    setRepoPopup(false);
  }

  function showView(next: View) {
    setView(next);
    setPanel(false);
  }

  async function ensureChat() {
    if (chatId) return chatId;
    const created = await api<ChatItem>("/api/chats", {
      method: "POST",
      body: JSON.stringify({ title: "Novo chat", mode, model: agentLabel }),
    });
    setChatId(created.id);
    await refreshChats();
    return created.id;
  }

  async function send(text = draft) {
    const question = text.trim();
    if (!question || busy) return;
    if (!canChat) {
      showView("providers");
      setError("Conecte um provedor para enviar mensagens.");
      return;
    }
    if (agentLabel !== model) setModel(agentLabel);
    if (!projectOpen) {
      setView("chat");
      setError("Abra um arquivo, uma pasta ou conecte um repositório.");
      return;
    }
    setBusy(true);
    setDraft("");
    setMessages((prev) => [...prev, { role: "user", text: question }]);
    try {
      const id = await ensureChat();
      const result = await api<{ messages: ChatMessage[] }>(`/api/chats/${id}/messages`, {
        method: "POST",
        body: JSON.stringify({ text: question }),
      });
      setMessages(result.messages);
      await refreshChats();
      await refreshProviders();
      if (mode === "training") await refreshSide();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  }

  async function openChat(id: string) {
    try {
      const data = await api<{ chat: ChatItem; messages: ChatMessage[] }>(`/api/chats/${id}`);
      setChatId(id);
      setMessages(data.messages);
      setMode(data.chat.mode);
      setModel(data.chat.model);
      showView("chat");
    } catch (err) {
      setError((err as Error).message);
    }
  }

  async function changeModel(next: string) {
    if (!canChat || next === "Conecte um provedor") {
      showView("providers");
      return;
    }
    setModel(next);
    if (!chatId) return;
    try {
      await api(`/api/chats/${chatId}/model`, { method: "POST", body: JSON.stringify({ model: next }) });
      await refreshChats();
    } catch (err) {
      setError((err as Error).message);
    }
  }

  function startChat() {
    setChatId(null);
    setMessages([]);
    showView("chat");
    setDraft("");
  }

  return (
    <div
      className={`app mode-${mode} ${sidebar ? "" : "sidebar-collapsed"} ${panelOpen ? "" : "panel-collapsed"}${resizing ? " resizing" : ""}`}
      data-mode={mode}
      style={{ "--sidebar-width": `${sidebarWidth}px`, "--panel-width": `${panelWidth}px` } as CSSProperties}
    >
      <aside className="sidebar">
        {sidebar ? (
          <ResizeHandle
            side="sidebar"
            width={sidebarWidth}
            min={SIDEBAR_MIN}
            max={SIDEBAR_MAX}
            onResize={(width) => setSidebarWidth(clampSidebar(width, panelOpen ? panelWidth : 0))}
            onReset={() => setSidebarWidth(SIDEBAR_DEFAULT)}
            onDrag={(active) => setResizing(active ? "sidebar" : null)}
          />
        ) : null}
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
          <button className="icon-btn" title="Novo chat" onClick={startChat}>
            <SquarePen size={15} />
          </button>
          <button className="icon-btn" title="Abrir" onClick={() => chooseMode(mode)}>
            <FolderGit2 size={15} />
          </button>
          <button className="icon-btn" title="Limpar busca" onClick={() => setQuery("")}>
            <ListFilter size={15} />
          </button>
        </div>
        <div className="side-scroll">
          {visibleChats.length === 0 ? (
            <p className="empty-chats">Nenhum chat ainda. O histórico aparece quando a API do cliente gravar uma conversa.</p>
          ) : null}
          {visibleChats.map((chat) => (
            <button
              key={chat.id}
              className={`thread mode-${chat.mode} ${chatId === chat.id ? "active" : ""}`}
              onClick={() => openChat(chat.id)}
            >
              <div className="thread-top">
                <span className="proj">
                  <i className={`glyph ${chat.mode}`}>{chat.mode === "training" ? "TR" : chat.mode === "dataset" ? "DS" : "PR"}</i>
                  {MODES[chat.mode]?.label || chat.mode}
                </span>
                <span>{chatAgentLabel(providers, chat.model)}</span>
              </div>
              <strong>{chat.title}</strong>
            </button>
          ))}
        </div>
        <div className="sidebar-foot">
          <button className="icon-btn" title="Providers" onClick={() => showView("providers")}>
            <Settings size={15} />
          </button>
          <button className={`icon-btn ${view === "pulls" ? "on" : ""}`} title="Pull requests" onClick={() => showView("pulls")}>
            <GitPullRequest size={15} />
          </button>
          <button className={`icon-btn ${view === "issues" ? "on" : ""}`} title="Issues" onClick={() => showView("issues")}>
            <CircleDot size={15} />
          </button>
          <div className="usage-strip" aria-label="Uso dos provedores">
            {usage.map((item) => (
              <span key={item.id} className="usage-ring" title={`${item.name}: ${item.percent}%`}>
                <svg viewBox="0 0 36 36" aria-hidden="true">
                  <circle cx="18" cy="18" r="15" />
                  <circle
                    cx="18"
                    cy="18"
                    r="15"
                    style={{ strokeDasharray: `${Math.max(0, Math.min(100, item.percent)) * 0.942} 94.2` }}
                  />
                </svg>
                <ProviderLogo kind={item.kind} />
              </span>
            ))}
          </div>
        </div>
      </aside>

      <main className="stage">
        <header className="topbar">
          <div className="crumb">
            <button className="icon-btn" onClick={() => setSidebar((value) => !value)} title="Sidebar">
              <PanelLeft size={15} />
            </button>
            <span className={`proj-ico ${mode}`}>{mode === "training" ? "TR" : mode === "dataset" ? "DS" : "PR"}</span>
            <span>{projectOpen ? projectName : "StillkCode"}</span>
            <span>/</span>
            <b>{view === "chat" ? modeInfo.label : view === "providers" ? "Providers" : view === "pulls" ? "Pull requests" : view === "issues" ? "Issues" : view}</b>
          </div>
          <div className="top-actions">
            {projectOpen ? (
              <div className="view-switch">
                {([
                  ["chat", "Chat"],
                  ["workspace", "Código"],
                  ["datasets", "Dados"],
                  ["experiments", "Treino"],
                  ["registry", "Modelos"],
                  ["pipelines", "Deploy"],
                ] as [View, string][]).map(([id, label]) => (
                  <button key={id} className={`chip ${view === id ? "on" : ""}`} onClick={() => showView(id)}>{label}</button>
                ))}
              </div>
            ) : null}
            <button className={`chip ${view === "providers" ? "on" : ""}`} onClick={() => showView("providers")}>Providers</button>
            <button className={`icon-btn ${terminal ? "on" : ""}`} onClick={() => setTerminal((value) => !value)} title="Terminal">
              <TerminalSquare size={15} />
            </button>
            {panelAllowed ? (
              <button className={`icon-btn ${panelOpen ? "on" : ""}`} onClick={() => setPanel((value) => !value)} title="Painel">
                <PanelRight size={15} />
              </button>
            ) : null}
          </div>
        </header>
        {error ? <div className="banner">{error}</div> : null}
        <div className="canvas">
          {view === "chat" ? (
            <div className="chat-stage">
              <div className="chat-scroll">
                <div className="chat">
                  {messages.length === 0 ? (
                    <div className="home">
                      <img src="/mark.svg" alt="" />
                      <h1>O que vamos abrir?</h1>
                      <p>Escolha um modo. As sugestões do chat mudam com a seleção.</p>
                      <div className="mode-grid">
                        {(Object.keys(MODES) as Mode[]).map((id) => (
                          <button key={id} className={`mode-card ${id} ${mode === id ? "on" : ""}`} onClick={() => chooseMode(id)}>
                            <strong>{MODES[id].label}</strong>
                            <span>{MODES[id].hint}</span>
                          </button>
                        ))}
                      </div>
                      <OpenActions onFile={() => pickLocal("file")} onFolder={() => pickLocal("folder")} onRepo={() => setRepoPopup(true)} />
                      <div className="suggests">
                        {modeInfo.suggestions.map((item) => (
                          <button key={item} className="suggest" disabled={!canChat} onClick={() => send(item)}>{item}</button>
                        ))}
                      </div>
                    </div>
                  ) : (
                    <>
                      <OpenActions onFile={() => pickLocal("file")} onFolder={() => pickLocal("folder")} onRepo={() => setRepoPopup(true)} />
                      <div className="work">{modeInfo.label} · {agentLabel}</div>
                      {messages.map((message, idx) =>
                        message.role === "user" ? (
                          <div key={message.id || idx} className="bubble-user">{message.text}</div>
                        ) : (
                          <div key={message.id || idx} className="assistant">{message.text}</div>
                        ),
                      )}
                    </>
                  )}
                </div>
              </div>
              <div className="composer-dock">
                <div className="composer">
                  <textarea
                    value={draft}
                    placeholder={canChat ? modeInfo.placeholder : NO_PROVIDER}
                    rows={2}
                    onChange={(e) => setDraft(e.target.value)}
                    onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); } }}
                  />
                  <div className="composer-bar">
                    <div className="composer-left">
                      <button className="icon-btn" title="Abrir" onClick={() => chooseMode(mode)}><Paperclip size={15} /></button>
                    </div>
                    <div className="composer-right">
                      {canChat ? (
                        <select className="model-select" value={agentLabel} onChange={(e) => changeModel(e.target.value)} aria-label="Modelo do chat">
                          {modelChoices.map((item) => <option key={item}>{item}</option>)}
                        </select>
                      ) : (
                        <button className="model-select model-connect" type="button" onClick={() => showView("providers")} aria-label="Modelo do chat">
                          {NO_PROVIDER}
                        </button>
                      )}
                      <button className="icon-btn" title="Voz" type="button"><Mic size={15} /></button>
                      <button className={`send ${canChat && draft.trim() ? "ready" : ""}`} disabled={!canChat} onClick={() => send()}><ArrowUp size={15} /></button>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          ) : null}
          {view === "workspace" ? <WorkspaceView key={`${workspace}:${openedFile}`} initialFile={openedFile} onError={setError} onGit={refreshGit} /> : null}
          {view === "datasets" ? <DatasetView onError={setError} /> : null}
          {view === "experiments" ? <ExperimentView onError={setError} /> : null}
          {view === "registry" ? <RegistryView onError={setError} /> : null}
          {view === "pipelines" ? <PipelineView onError={setError} /> : null}
          {view === "pulls" ? <ActivityView kind="pulls" refreshKey={activityTick} onConfigure={() => setRepoPopup(true)} onError={setError} /> : null}
          {view === "issues" ? <ActivityView kind="issues" refreshKey={activityTick} onConfigure={() => setRepoPopup(true)} onError={setError} /> : null}
          {view === "providers" ? (
            <ProviderView
              providers={providers}
              onError={setError}
              onSaved={async (name) => {
                await refreshProviders();
                setModel(name);
              }}
              onChanged={refreshProviders}
            />
          ) : null}
        </div>
        {terminal ? <TerminalPane /> : null}
      </main>

      <aside className="panel">
        {panelOpen ? (
          <ResizeHandle
            side="panel"
            width={panelWidth}
            min={PANEL_MIN}
            max={PANEL_MAX}
            onResize={(width) => setPanelWidth(clampPanel(width, sidebar ? sidebarWidth : 0))}
            onReset={() => setPanelWidth(PANEL_DEFAULT)}
            onDrag={(active) => setResizing(active ? "panel" : null)}
          />
        ) : null}
          <RightPanel
            tab={panelTab}
            menu={panelMenu}
            projectOpen={projectOpen}
            workspace={workspace}
            branch={branch}
            remote={remote}
            gitFiles={gitFiles}
            channels={channels}
            model={agentLabel}
            onTab={(tab) => { setPanelTab(tab); setPanelMenu(false); }}
            onMenu={() => setPanelMenu((value) => !value)}
            onCloseMenu={() => setPanelMenu(false)}
            onMinimize={() => setPanel(false)}
            onOpenFile={(path) => { setOpenedFile(path); showView("workspace"); }}
            onError={setError}
          />
        </aside>

      {repoPopup ? (
        <RepoPopup
          onClose={() => {
            setRepoPopup(false);
            setActivityTick((value) => value + 1);
          }}
          onError={setError}
          onConnect={connectRepo}
        />
      ) : null}
    </div>
  );
}

const SIDEBAR_DEFAULT = 280;
const SIDEBAR_MIN = 180;
const SIDEBAR_MAX = 520;
const PANEL_DEFAULT = 292;
const PANEL_MIN = 220;
const PANEL_MAX = 560;
const CENTER_MIN = 320;

function readStoredWidth(key: string, fallback: number, min: number, max: number) {
  const raw = localStorage.getItem(key);
  if (raw == null || raw === "") return fallback;
  const stored = Number(raw);
  if (!Number.isFinite(stored)) return fallback;
  return Math.min(max, Math.max(min, Math.round(stored)));
}

function clampSidebar(width: number, otherWidth: number) {
  const overlay = window.innerWidth <= 820;
  const reserved = overlay ? 0 : otherWidth;
  const cap = overlay ? Math.floor(window.innerWidth * 0.86) : SIDEBAR_MAX;
  const room = Math.max(SIDEBAR_MIN, window.innerWidth - reserved - (overlay ? 0 : CENTER_MIN));
  return Math.min(SIDEBAR_MAX, cap, room, Math.max(SIDEBAR_MIN, Math.round(width)));
}

function clampPanel(width: number, otherWidth: number) {
  const narrow = window.innerWidth <= 820;
  const reserved = narrow ? 0 : otherWidth;
  const center = narrow ? 160 : CENTER_MIN;
  const room = Math.max(PANEL_MIN, window.innerWidth - reserved - center);
  return Math.min(PANEL_MAX, room, Math.max(PANEL_MIN, Math.round(width)));
}

function ResizeHandle({
  side,
  width,
  min,
  max,
  onResize,
  onReset,
  onDrag,
}: {
  side: "sidebar" | "panel";
  width: number;
  min: number;
  max: number;
  onResize: (width: number) => void;
  onReset: () => void;
  onDrag: (active: boolean) => void;
}) {
  const drag = useRef<{ x: number; width: number } | null>(null);

  function apply(next: number) {
    onResize(next);
  }

  function onPointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, width };
    onDrag(true);
    document.body.classList.add("resizing-panels");
  }

  function onPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    if (!drag.current) return;
    const delta = event.clientX - drag.current.x;
    apply(side === "sidebar" ? drag.current.width + delta : drag.current.width - delta);
  }

  function endDrag(event: ReactPointerEvent<HTMLDivElement>) {
    if (!drag.current) return;
    drag.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    onDrag(false);
    document.body.classList.remove("resizing-panels");
  }

  return (
    <div
      className={`resize-handle ${side === "sidebar" ? "left" : "right"}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={side === "sidebar" ? "Redimensionar barra esquerda" : "Redimensionar barra direita"}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={width}
      tabIndex={0}
      title="Redimensionar"
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
      onDoubleClick={onReset}
      onKeyDown={(event) => {
        const step = event.shiftKey ? 32 : 12;
        if (event.key === "ArrowLeft") {
          event.preventDefault();
          apply(side === "sidebar" ? width - step : width + step);
        } else if (event.key === "ArrowRight") {
          event.preventDefault();
          apply(side === "sidebar" ? width + step : width - step);
        } else if (event.key === "Home") {
          event.preventDefault();
          onReset();
        }
      }}
    />
  );
}

const PANEL_ITEMS: { id: PanelTab; label: string; key: string }[] = [
  { id: "browser", label: "Navegador", key: "B" },
  { id: "terminal", label: "Terminal", key: "T" },
  { id: "files", label: "Arquivos", key: "F" },
  { id: "diff", label: "Diff", key: "D" },
  { id: "pull", label: "Pull request", key: "P" },
  { id: "linked", label: "Itens ligados", key: "L" },
  { id: "device", label: "Dispositivo", key: "M" },
  { id: "agents", label: "Subagentes", key: "A" },
  { id: "sidechat", label: "Chat lateral", key: "S" },
];

function RightPanel({
  tab,
  menu,
  projectOpen,
  workspace,
  branch,
  remote,
  gitFiles,
  channels,
  model,
  onTab,
  onMenu,
  onCloseMenu,
  onMinimize,
  onOpenFile,
  onError,
}: {
  tab: PanelTab;
  menu: boolean;
  projectOpen: boolean;
  workspace: string;
  branch: string;
  remote: string | null;
  gitFiles: { path: string; status: string }[];
  channels: { id: string; name: string; status: string }[];
  model: string;
  onTab: (tab: PanelTab) => void;
  onMenu: () => void;
  onCloseMenu: () => void;
  onMinimize: () => void;
  onOpenFile: (path: string) => void;
  onError: (value: string) => void;
}) {
  const [tree, setTree] = useState<FileNode | null>(null);
  const [diff, setDiff] = useState("");
  const [device, setDevice] = useState<{ host: string; os: string; arch: string; workspace: string } | null>(null);
  const [pull, setPull] = useState<{ title: string; url: string; state: string; number: number } | null>(null);
  const [browserUrl, setBrowserUrl] = useState("https://example.com");
  const [sideDraft, setSideDraft] = useState("");
  const [sideMessages, setSideMessages] = useState<string[]>([]);
  const current = PANEL_ITEMS.find((item) => item.id === tab) || PANEL_ITEMS[3];

  useEffect(() => {
    if (!projectOpen) {
      setTree(null);
      setDiff("");
      setPull(null);
      return;
    }
    api<FileNode>("/api/files").then(setTree).catch((err: Error) => onError(err.message));
    api<{ diff: string }>("/api/git/diff").then((data) => setDiff(data.diff || "")).catch((err: Error) => onError(err.message));
    api<{ pull_request: { title: string; url: string; state: string; number: number } | null }>("/api/git/pull-request")
      .then((data) => setPull(data.pull_request))
      .catch((err: Error) => onError(err.message));
  }, [projectOpen, tab, onError]);

  useEffect(() => {
    api<{ host: string; os: string; arch: string; workspace: string }>("/api/device")
      .then(setDevice)
      .catch((err: Error) => onError(err.message));
  }, [onError, workspace]);

  return (
    <div className="right-panel" onClick={onCloseMenu}>
      <div className="right-head">
        <button className="right-tab" onClick={(event) => { event.stopPropagation(); onMenu(); }}>
          <span>{current.label}</span>
        </button>
        <button className="icon-btn" title="Painéis" onClick={(event) => { event.stopPropagation(); onMenu(); }}><Plus size={15} /></button>
        <button className="icon-btn" title="Minimizar" onClick={onMinimize}><PanelRight size={15} /></button>
      </div>
      {menu ? (
        <div className="right-menu" onClick={(event) => event.stopPropagation()}>
          {PANEL_ITEMS.map((item) => (
            <button key={item.id} className={tab === item.id ? "on" : ""} onClick={() => onTab(item.id)}>
              <span>{item.label}</span>
              <kbd>{item.key}</kbd>
            </button>
          ))}
        </div>
      ) : null}
      <div className="right-body">
        {tab === "diff" ? (
          !projectOpen || (!diff.trim() && gitFiles.length === 0) ? (
            <p className="right-empty">Nenhuma alteração nesta seleção.</p>
          ) : (
            <div className="right-stack">
              {gitFiles.map((file) => (
                <button key={file.path} className="panel-row" onClick={() => onOpenFile(file.path)}>
                  <span className="label">{file.path}</span>
                  <span className="muted">{file.status}</span>
                </button>
              ))}
              {diff.trim() ? <pre className="right-pre">{diff}</pre> : null}
            </div>
          )
        ) : null}
        {tab === "files" ? (
          !projectOpen || !tree ? (
            <p className="right-empty">Abra uma pasta para ver os arquivos.</p>
          ) : (
            <PanelFileTree node={tree} onOpen={onOpenFile} />
          )
        ) : null}
        {tab === "terminal" ? <TerminalPane embedded /> : null}
        {tab === "browser" ? (
          <div className="right-stack">
            <input value={browserUrl} onChange={(event) => setBrowserUrl(event.target.value)} />
            <iframe className="right-frame" title="Navegador" src={browserUrl} />
          </div>
        ) : null}
        {tab === "pull" ? (
          pull ? (
            <div className="right-stack">
              <strong>#{pull.number} {pull.title}</strong>
              <span className="muted">{pull.state}</span>
              <a href={pull.url} target="_blank" rel="noreferrer">{pull.url}</a>
            </div>
          ) : (
            <p className="right-empty">{projectOpen ? `Nenhum pull request em ${branch}${remote ? ` · ${remote}` : ""}.` : "Nenhum pull request nesta seleção."}</p>
          )
        ) : null}
        {tab === "linked" ? (
          <div className="right-stack">
            <div className="panel-row"><span className="label">Modelo</span><span>{model}</span></div>
            <div className="panel-row"><span className="label">Branch</span><span>{projectOpen ? branch : "—"}</span></div>
            {channels.length === 0 ? <p className="right-empty">Nenhum item ligado.</p> : null}
            {channels.map((channel) => (
              <div key={channel.id} className="panel-row"><span className="label">{channel.name}</span><span>{channel.status}</span></div>
            ))}
          </div>
        ) : null}
        {tab === "device" ? (
          <div className="right-stack">
            <div className="panel-row"><span className="label">Máquina</span><span>{device?.host || "—"}</span></div>
            <div className="panel-row"><span className="label">Sistema</span><span>{device ? `${device.os} ${device.arch}` : "—"}</span></div>
            <div className="panel-row"><span className="label">Workspace</span><span>{projectOpen ? (workspace || device?.workspace) : "nenhum"}</span></div>
          </div>
        ) : null}
        {tab === "agents" ? <p className="right-empty">Nenhum subagente nesta sessão.</p> : null}
        {tab === "sidechat" ? (
          <div className="right-stack side-chat">
            {sideMessages.length === 0 ? <p className="right-empty">Chat lateral vazio.</p> : null}
            {sideMessages.map((item, index) => <div key={index} className="change-item">{item}</div>)}
            <input
              value={sideDraft}
              onChange={(event) => setSideDraft(event.target.value)}
              placeholder="Nota do chat lateral"
              onKeyDown={(event) => {
                if (event.key === "Enter" && sideDraft.trim()) {
                  setSideMessages((prev) => [...prev, sideDraft.trim()]);
                  setSideDraft("");
                }
              }}
            />
          </div>
        ) : null}
      </div>
    </div>
  );
}

function PanelFileTree({ node, onOpen }: { node: FileNode; onOpen: (path: string) => void }) {
  if (node.kind === "file") {
    return <button className="file" onClick={() => onOpen(node.path)}>{node.name}</button>;
  }
  return (
    <div>
      {node.path ? <div className="folder">{node.name}</div> : null}
      {node.children.map((child) => <PanelFileTree key={child.path || child.name} node={child} onOpen={onOpen} />)}
    </div>
  );
}

function ProviderView({
  providers,
  onError,
  onSaved,
  onChanged,
}: {
  providers: ProviderItem[];
  onError: (value: string) => void;
  onSaved: (name: string) => Promise<void>;
  onChanged: () => Promise<void>;
}) {
  const [catalog, setCatalog] = useState<{ kind: string; name: string; base_url: string; protocol: string; model: string }[]>([]);
  const [kind, setKind] = useState("openai");
  const [name, setName] = useState("OpenAI");
  const [baseUrl, setBaseUrl] = useState("https://api.openai.com/v1");
  const [apiKey, setApiKey] = useState("");
  const [modelName, setModelName] = useState("gpt-4.1-mini");
  const [protocol, setProtocol] = useState("openai");
  const [checked, setChecked] = useState("ainda não verificado");
  const [status, setStatus] = useState("");

  useEffect(() => {
    api<typeof catalog>("/api/providers/catalog")
      .then(setCatalog)
      .catch((err: Error) => onError(err.message));
  }, [onError]);

  function applyKind(next: string) {
    const item = catalog.find((entry) => entry.kind === next);
    const saved = providers.find((entry) => entry.kind === next);
    setKind(next);
    setStatus("");
    if (saved) {
      setName(saved.name);
      setBaseUrl(saved.base_url);
      setModelName(saved.model);
      setProtocol(saved.protocol);
      return;
    }
    if (!item) return;
    setName(item.name);
    setBaseUrl(item.base_url);
    setModelName(item.model);
    setProtocol(item.protocol);
  }

  async function save() {
    try {
      const saved = await api<ProviderItem>("/api/providers", {
        method: "POST",
        body: JSON.stringify({
          kind,
          name,
          base_url: baseUrl,
          api_key: apiKey,
          model: modelName,
          protocol,
        }),
      });
      setApiKey("");
      await onSaved(saved.name);
    } catch (err) {
      onError((err as Error).message);
    }
  }

  async function activate(id: string, providerName: string) {
    try {
      await api(`/api/providers/${id}/activate`, { method: "POST" });
      await onSaved(providerName);
    } catch (err) {
      onError((err as Error).message);
    }
  }

  async function remove(id: string) {
    try {
      await api(`/api/providers/${id}/delete`, { method: "POST" });
      await onChanged();
    } catch (err) {
      onError((err as Error).message);
    }
  }

  const selected = providers.find((item) => item.kind === kind);
  const rows = catalog.length ? catalog : [{ kind: "openai", name: "OpenAI", base_url: "", protocol: "openai", model: "" }];

  async function toggle(provider: ProviderItem | undefined, enabled: boolean) {
    if (!provider) return;
    try {
      await api(`/api/providers/${provider.id}/enabled`, { method: "POST", body: JSON.stringify({ enabled }) });
      await onChanged();
    } catch (err) {
      onError((err as Error).message);
    }
  }

  async function checkSelected() {
    if (!selected) {
      setStatus("Conecte o provider para verificar.");
      return;
    }
    try {
      const result = await api<{ status: string }>(`/api/providers/${selected.id}/check`, { method: "POST" });
      setStatus(result.status);
      setChecked("agora");
    } catch (err) {
      setStatus((err as Error).message);
      setChecked("agora");
    }
  }

  return (
    <section className="providers-shell">
      <div className="providers-head">
        <div className="providers-title">
          <h2>Providers</h2>
          <button className="icon-btn" title="Adicionar provider" onClick={() => applyKind("custom")}><Plus size={15} /></button>
        </div>
        <button className="ghost" onClick={checkSelected}>{checked}</button>
      </div>
      <div className="providers-layout">
        <div className="providers-list">
          {rows.map((item) => {
            const saved = providers.find((entry) => entry.kind === item.kind);
            const connected = Boolean(saved?.has_key || (saved && item.kind === "ollama"));
            return (
              <button key={item.kind} className={`provider-item ${kind === item.kind ? "on" : ""}`} onClick={() => applyKind(item.kind)}>
                <ProviderLogo kind={item.kind} />
                <span className="provider-copy">
                  <strong>{saved?.name || item.name}</strong>
                  <small className={connected ? "ok" : "bad"}>
                    {saved ? (saved.enabled ? (connected ? "Conectado" : "Sem chave") : "Desligado") : "Não conectado"}
                    {saved ? ` · ${saved.model}` : ""}
                  </small>
                </span>
                <span
                  className={`switch ${saved?.enabled ? "on" : ""}`}
                  onClick={(event) => {
                    event.stopPropagation();
                    toggle(saved, !saved?.enabled);
                  }}
                />
              </button>
            );
          })}
          <button className="provider-add" onClick={() => applyKind("custom")}>+ Adicionar provider</button>
        </div>
        <div className="provider-detail">
          <div className="provider-detail-title">
            <ProviderLogo kind={kind} />
            <h3>{name}</h3>
          </div>
          <div className="detail-block">
            <strong>Status</strong>
            <p className={selected ? "ok" : "bad"}>{status || (selected ? "Conectado. A chave fica no servidor." : "Não conectado. Informe a chave e conecte.")}</p>
          </div>
          <label>Nome de exibição<input value={name} onChange={(event) => setName(event.target.value)} /></label>
          <label>URL base<input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} placeholder="https://opencode.ai/inference/custom/id" /></label>
          <label>Modelo<input value={modelName} onChange={(event) => setModelName(event.target.value)} /></label>
          <label>Protocolo
            <select value={protocol} onChange={(event) => setProtocol(event.target.value)}>
              <option value="openai">OpenAI compatível</option>
              <option value="anthropic">Anthropic</option>
            </select>
          </label>
          <div className="detail-block">
            <strong>Conta</strong>
            <p>A chave de API fica só no servidor e não volta para a tela.</p>
            <input type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={selected?.has_key ? "chave salva" : "cole a chave de API"} />
          </div>
          <div className="row">
            <button className="solid" onClick={save}>Conectar</button>
            {selected ? <button className="ghost" onClick={() => activate(selected.id, selected.name)}>{selected.active ? "Ativo" : "Usar no chat"}</button> : null}
            {selected ? <button className="ghost" onClick={() => remove(selected.id)}>Remover</button> : null}
          </div>
        </div>
      </div>
    </section>
  );
}

function ActivityView({
  kind,
  refreshKey,
  onConfigure,
  onError,
}: {
  kind: "pulls" | "issues";
  refreshKey: number;
  onConfigure: () => void;
  onError: (value: string) => void;
}) {
  const [configured, setConfigured] = useState(true);
  const [items, setItems] = useState<RepoActivity[]>([]);
  const [errors, setErrors] = useState<string[]>([]);
  const [busy, setBusy] = useState(true);

  useEffect(() => {
    let active = true;
    setBusy(true);
    api<{ configured: boolean; items: RepoActivity[]; errors?: string[] }>(kind === "pulls" ? "/api/repos/pulls" : "/api/repos/issues")
      .then((data) => {
        if (!active) return;
        setConfigured(data.configured);
        setItems(data.items || []);
        setErrors(data.errors || []);
      })
      .catch((err: Error) => onError(err.message))
      .finally(() => {
        if (active) setBusy(false);
      });
    return () => {
      active = false;
    };
  }, [kind, onError, refreshKey]);

  return (
    <div className="page activity-page">
      <div className="activity-head">
        <h2>{kind === "pulls" ? "Pull requests" : "Issues"}</h2>
      </div>
      {busy ? <p className="muted">Carregando…</p> : null}
      {!busy && !configured ? (
        <div className="activity-empty">
          <p>Nenhum ambiente configurado. Conecte GitHub, Bitbucket ou outro serviço para ver {kind === "pulls" ? "os pull requests" : "as issues"}.</p>
          <button className="chip" onClick={onConfigure}>Configurar ambiente</button>
        </div>
      ) : null}
      {!busy && configured && items.length === 0 ? (
        <p className="muted">{kind === "pulls" ? "Nenhum pull request encontrado." : "Nenhuma issue encontrada."}</p>
      ) : null}
      {errors.map((item) => <p key={item} className="muted">{item}</p>)}
      <div className="activity-list">
        {items.map((item) => (
          <a key={item.id} className="activity-row" href={item.url} target="_blank" rel="noreferrer">
            <RepoLogo kind={item.kind || "github"} />
            <span>
              <strong>{item.title}</strong>
              <small>{item.repo || item.host} · #{item.number} · {item.state}{item.author ? ` · ${item.author}` : ""}</small>
            </span>
          </a>
        ))}
      </div>
    </div>
  );
}

function OpenActions({ onFile, onFolder, onRepo }: { onFile: () => void; onFolder: () => void; onRepo: () => void }) {
  return (
    <div className="open-actions">
      <div className="open-row">
        <button className="chip" onClick={onFile}>Abrir arquivo</button>
        <button className="chip" onClick={onFolder}>Abrir pasta</button>
        <button className="chip" onClick={onRepo}>Conectar repo</button>
      </div>
    </div>
  );
}

function RepoPopup({
  onClose,
  onError,
  onConnect,
}: {
  onClose: () => void;
  onError: (value: string) => void;
  onConnect: (url: string, hostId?: string) => Promise<void>;
}) {
  const hosts = [
    { kind: "github", name: "GitHub", hint: "Token com acesso aos repositórios" },
    { kind: "gitlab", name: "GitLab", hint: "Personal access token" },
    { kind: "bitbucket", name: "Bitbucket", hint: "Token ou usuário:senha de app" },
    { kind: "azure", name: "Azure DevOps", hint: "PAT e organização" },
    { kind: "url", name: "URL Git", hint: "Clone direto por URL" },
  ];
  const [kind, setKind] = useState("github");
  const [token, setToken] = useState("");
  const [org, setOrg] = useState("");
  const [url, setUrl] = useState("");
  const [saved, setSaved] = useState<RepoHost[]>([]);
  const [repos, setRepos] = useState<RemoteRepo[]>([]);
  const [hostId, setHostId] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api<RepoHost[]>("/api/repos/hosts").then(setSaved).catch((err: Error) => onError(err.message));
  }, [onError]);

  async function connectHost() {
    setBusy(true);
    try {
      const base = kind === "azure" ? `https://dev.azure.com/${org.trim()}` : undefined;
      const host = await api<RepoHost>("/api/repos/hosts", {
        method: "POST",
        body: JSON.stringify({ kind, token, base_url: base, name: hosts.find((item) => item.kind === kind)?.name }),
      });
      setToken("");
      setHostId(host.id);
      setSaved(await api<RepoHost[]>("/api/repos/hosts"));
      setRepos(await api<RemoteRepo[]>(`/api/repos/hosts/${host.id}/repos`));
    } catch (err) {
      onError((err as Error).message);
    } finally {
      setBusy(false);
    }
  }

  async function loadHost(id: string) {
    setBusy(true);
    try {
      setHostId(id);
      setRepos(await api<RemoteRepo[]>(`/api/repos/hosts/${id}/repos`));
    } catch (err) {
      onError((err as Error).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="modal-back" onClick={onClose}>
      <div className="modal repo-modal" onClick={(event) => event.stopPropagation()}>
        <h2>Conectar repositório</h2>
        <div className="repo-hosts">
          {hosts.map((host) => (
            <button key={host.kind} className={`repo-host ${kind === host.kind ? "on" : ""}`} onClick={() => { setKind(host.kind); setRepos([]); }}>
              <RepoLogo kind={host.kind} />
              <span>
                <strong>{host.name}</strong>
                <small>{host.hint}</small>
              </span>
            </button>
          ))}
        </div>
        {kind === "url" ? (
          <div className="open-form">
            <input value={url} onChange={(event) => setUrl(event.target.value)} placeholder="https://github.com/org/repo.git" />
            <button className="solid" onClick={() => onConnect(url)}>Conectar</button>
          </div>
        ) : (
          <>
            {kind === "azure" ? <input value={org} onChange={(event) => setOrg(event.target.value)} placeholder="Organização" /> : null}
            <input type="password" value={token} onChange={(event) => setToken(event.target.value)} placeholder="Token de acesso" />
            <button className="solid" disabled={busy} onClick={connectHost}>{busy ? "Conectando..." : "Conectar e listar repos"}</button>
          </>
        )}
        {saved.length ? (
          <div className="repo-saved">
            {saved.map((host) => (
              <button key={host.id} className={`chip ${hostId === host.id ? "on" : ""}`} onClick={() => loadHost(host.id)}>
                {host.name} · {host.account}
              </button>
            ))}
          </div>
        ) : null}
        <div className="repo-list">
          {repos.map((repo) => (
            <button key={repo.full_name} className="panel-row" onClick={() => onConnect(repo.clone_url, hostId)}>
              <span className="label">{repo.full_name}</span>
              <span className="muted">{repo.private ? "privado" : "público"}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

function WorkspaceView({ initialFile, onError, onGit }: { initialFile: string; onError: (value: string) => void; onGit: () => void }) {
  const [tree, setTree] = useState<FileNode | null>(null);
  const [openPath, setOpenPath] = useState(initialFile);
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
    openFile(initialFile, true);
  }, [initialFile]);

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

function TerminalPane({ embedded = false }: { embedded?: boolean }) {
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
    <div className={embedded ? "terminal-drawer embedded" : "terminal-drawer"}>
      {embedded ? null : <div className="tabs"><span className="muted">Terminal</span></div>}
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
