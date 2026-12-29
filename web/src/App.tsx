import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode, type PointerEvent as ReactPointerEvent } from "react";
import Editor from "@monaco-editor/react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import {
  ArrowUp,
  ChevronDown,
  ChevronRight,
  CircleDot,
  File,
  FileCode2,
  FileJson,
  FileSpreadsheet,
  FileText,
  Folder,
  FolderGit2,
  FolderOpen,
  Package,
  GitBranch,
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
  X,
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
import { isConnectProvider, isDefaultChatTitle, translateError, useI18n } from "./i18n";
import { ProviderLogo, RepoLogo } from "./logos";

type View = "chat" | "datasets" | "experiments" | "registry" | "pipelines" | "providers" | "pulls" | "issues";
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
type PanelTab = "code" | "browser" | "terminal" | "files" | "diff" | "pull" | "linked" | "device" | "agents" | "sidechat";
type ChatItem = { id: string; title: string; mode: Mode; model: string; updated_at: string; project_path?: string | null; branch?: string | null };
type ProjectItem = { id: string; name: string; path: string; language: string; last_opened_at?: string | null };
type GitChange = { path: string; status: string; additions: number; deletions: number; patch: string };
type ChatMessage = { id?: string; role: "user" | "assistant"; text: string };
type AgentRun = {
  id: string;
  title: string;
  task: string;
  provider: string;
  status: string;
  result: string;
  files: string[];
  error: string;
};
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

function samePath(left?: string | null, right?: string | null) {
  const normalize = (value?: string | null) => (value || "")
    .trim()
    .replace(/^\\\\\?\\/, "")
    .replace(/\\/g, "/")
    .replace(/\/+$/, "")
    .toLowerCase();
  return Boolean(left && right) && normalize(left) === normalize(right);
}

function providerReady(item: ProviderItem) {
  if (!item.enabled) return false;
  if (item.has_key || item.kind === "ollama") return true;
  const url = item.base_url.toLowerCase();
  return url.includes("127.0.0.1") || url.includes("localhost");
}

function connectedProvidersOf(providers: ProviderItem[]) {
  return providers.filter(providerReady);
}

function chatAgentLabel(providers: ProviderItem[], model: string, connectLabel: string) {
  const connected = connectedProvidersOf(providers);
  if (connected.length === 0) return connectLabel;
  if (connected.some((item) => item.name === model)) return model;
  return (connected.find((item) => item.active) || connected[0]).name;
}

function modeCopy(t: ReturnType<typeof useI18n>["t"]): Record<Mode, { label: string; hint: string; placeholder: string; suggestions: string[] }> {
  return {
    project: {
      label: t("project"),
      hint: t("projectHint"),
      placeholder: t("projectPlaceholder"),
      suggestions: [t("projectSuggest1"), t("projectSuggest2"), t("projectSuggest3")],
    },
    training: {
      label: t("training"),
      hint: t("trainingHint"),
      placeholder: t("trainingPlaceholder"),
      suggestions: [t("trainingSuggest1"), t("trainingSuggest2"), t("trainingSuggest3")],
    },
    dataset: {
      label: t("dataset"),
      hint: t("datasetHint"),
      placeholder: t("datasetPlaceholder"),
      suggestions: [t("datasetSuggest1"), t("datasetSuggest2"), t("datasetSuggest3")],
    },
  };
}

export default function App() {
  const { t, locale } = useI18n();
  const [view, setView] = useState<View>("chat");
  const [mode, setMode] = useState<Mode>("project");
  const [projectOpen, setProjectOpen] = useState(() => sessionStorage.getItem("stillk.project") === "1");
  const [workspace, setWorkspace] = useState("");
  const [branch, setBranch] = useState("no-git");
  const [remote, setRemote] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [viewport, setViewport] = useState(() => window.innerWidth);
  const [sidebar, setSidebar] = useState(() => window.innerWidth >= DOCK_MIN);
  const [panel, setPanel] = useState(() => window.innerWidth >= DOCK_MIN);
  const [sidebarPref, setSidebarPref] = useState(() => readStoredWidth("stillk.sidebarWidth", SIDEBAR_DEFAULT, SIDEBAR_MIN, SIDEBAR_MAX));
  const [panelPref, setPanelPref] = useState(() => readStoredWidth("stillk.panelWidth", PANEL_DEFAULT, PANEL_MIN, PANEL_MAX));
  const [resizing, setResizing] = useState<"sidebar" | "panel" | null>(null);
  const [terminal, setTerminal] = useState(false);
  const [gitFiles, setGitFiles] = useState<{ path: string; status: string }[]>([]);
  const [gitLog, setGitLog] = useState<{ hash: string; subject: string }[]>([]);
  const [commitMsg, setCommitMsg] = useState("update experiment");
  const [panelTabs, setPanelTabs] = useState<PanelTab[]>(["diff"]);
  const [panelTab, setPanelTab] = useState<PanelTab>("diff");
  const [panelMenu, setPanelMenu] = useState(false);
  const [repoPopup, setRepoPopup] = useState(false);
  const [openMenu, setOpenMenu] = useState(false);
  const [activityTick, setActivityTick] = useState(0);
  const [openedFile, setOpenedFile] = useState("");
  const [chats, setChats] = useState<ChatItem[]>([]);
  const [projects, setProjects] = useState<ProjectItem[]>([]);
  const [chatId, setChatId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [model, setModel] = useState("Connect a provider");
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

  async function refreshProjects() {
    try {
      setProjects(await api<ProjectItem[]>("/api/projects"));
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
    refreshChats();
    refreshProjects();
    refreshProviders();
    if (sessionStorage.getItem("stillk.project") === "1") {
      api<{ path: string }>("/api/workspace")
        .then(async (data) => {
          setWorkspace(data.path);
          await api("/api/workspace", { method: "POST", body: JSON.stringify({ path: data.path }) });
          await refreshProjects();
        })
        .catch((err: Error) => setError(err.message));
    }
  }, []);

  useEffect(() => {
    if (!projectOpen) return;
    refreshGit();
    refreshSide();
  }, [projectOpen, view, panelTab]);

  useEffect(() => {
    storeWidth("stillk.sidebarWidth", sidebarPref);
    storeWidth("stillk.panelWidth", panelPref);
  }, [sidebarPref, panelPref]);

  useEffect(() => {
    if (!openMenu) return;
    const onClick = () => setOpenMenu(false);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpenMenu(false);
    };
    window.addEventListener("click", onClick);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("click", onClick);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu]);

  useEffect(() => {
    if (!panelMenu) return;
    const onClick = () => setPanelMenu(false);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setPanelMenu(false);
    };
    window.addEventListener("click", onClick);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("click", onClick);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [panelMenu]);

  const panelAllowed = view !== "providers" && view !== "pulls" && view !== "issues" && (projectOpen || view === "chat");
  const panelOpen = panel && panelAllowed;
  const docked = viewport >= DOCK_MIN;
  const { sidebar: sidebarWidth, panel: panelWidth } = fitPanels(viewport, sidebarPref, panelPref, sidebar, panelOpen);

  function resizeSidebar(width: number) {
    if (docked && panelOpen && panelWidth !== (panelPref ?? defaultPanel(viewport))) setPanelPref(panelWidth);
    setSidebarPref(clampWidth(width, SIDEBAR_MIN, SIDEBAR_MAX, viewport, panelOpen ? panelWidth : 0));
  }

  function resizePanel(width: number) {
    if (docked && sidebar && sidebarWidth !== (sidebarPref ?? defaultSidebar(viewport))) setSidebarPref(sidebarWidth);
    setPanelPref(clampWidth(width, PANEL_MIN, PANEL_MAX, viewport, sidebar ? sidebarWidth : 0));
  }

  function openPanelTab(next: PanelTab) {
    setPanelTabs((prev) => (prev.includes(next) ? prev : [...prev, next]));
    setPanelTab(next);
    setPanelMenu(false);
    setPanel(true);
    if (next === "code") {
      setPanelPref((width) => ((width ?? PANEL_DEFAULT) <= PANEL_DEFAULT ? 520 : width));
    }
  }

  function closePanelTab(target: PanelTab) {
    const idx = panelTabs.indexOf(target);
    if (idx === -1) return;
    const next = panelTabs.filter((item) => item !== target);
    setPanelTabs(next);
    if (next.length === 0) {
      setPanel(false);
    } else if (panelTab === target) {
      setPanelTab(next[Math.max(0, idx - 1)]);
    }
  }

  function togglePanel() {
    if (panelOpen) {
      setPanel(false);
    } else {
      if (panelTabs.length === 0) {
        setPanelTabs(["diff"]);
        setPanelTab("diff");
      }
      setPanel(true);
    }
  }

  useEffect(() => {
    let wasDocked = window.innerWidth >= DOCK_MIN;
    const onResize = () => {
      const width = window.innerWidth;
      const isDocked = width >= DOCK_MIN;
      setViewport(width);
      if (isDocked !== wasDocked) {
        wasDocked = isDocked;
        setSidebar(isDocked);
        setPanel(isDocked);
      }
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  const visibleChats = chats.filter((chat) =>
    `${chat.title} ${chat.mode} ${chat.model} ${chat.branch || ""}`.toLowerCase().includes(query.toLowerCase()),
  );
  const matchesQuery = (text: string) => text.toLowerCase().includes(query.toLowerCase());
  const uniqueProjects = projects.filter((project, index) =>
    projects.findIndex((item) => samePath(item.path, project.path)) === index,
  );
  const knownProjects: ProjectItem[] =
    projectOpen && workspace && !uniqueProjects.some((project) => samePath(project.path, workspace))
      ? [{ id: `current:${workspace}`, name: workspace.split(/[\\/]/).filter(Boolean).pop() || workspace, path: workspace, language: "" }, ...uniqueProjects]
      : uniqueProjects;
  const projectGroups = knownProjects
    .map((project) => ({
      project,
      chats: visibleChats.filter((chat) => samePath(chat.project_path, project.path)),
    }))
    .filter((group) => !query.trim() || group.chats.length > 0 || matchesQuery(group.project.name));
  const looseChats = visibleChats.filter((chat) => !knownProjects.some((project) => samePath(project.path, chat.project_path)));
  const projectName = workspace.split(/[\\/]/).filter(Boolean).pop() || t("project");
  const added = gitFiles.filter((file) => /A|\?\?|added/i.test(file.status)).length;
  const removed = gitFiles.filter((file) => /D|deleted/i.test(file.status)).length;
  const modes = modeCopy(t);
  const modeInfo = modes[mode];
  const latestRun = runs[0];
  const latestAccuracy = [...(latestRun?.metrics || [])].reverse().find((metric: any) => metric.key === "accuracy")?.value;
  const connectedProviders = connectedProvidersOf(providers);
  const canChat = connectedProviders.length > 0;
  const connectLabel = t("connectProvider");
  const modelChoices = canChat ? connectedProviders.map((item) => item.name) : [connectLabel];
  const agentLabel = chatAgentLabel(providers, model, connectLabel);
  const branchLabel = branch === "sem-git" || branch === "no-git" ? t("noGit") : branch;

  useEffect(() => {
    setModel((current) => chatAgentLabel(providers, current, connectLabel));
  }, [providers, connectLabel]);

  async function markOpened(path: string) {
    setWorkspace(path);
    const git = await api<{ branch: string; files: { path: string; status: string }[]; remote?: string | null }>("/api/git/status");
    setBranch(git.branch);
    setGitFiles(git.files || []);
    setRemote(git.remote ?? null);
    setProjectOpen(true);
    sessionStorage.setItem("stillk.project", "1");
    if (panelTabs.length === 0) {
      setPanelTabs(["diff"]);
      setPanelTab("diff");
    }
    if (window.innerWidth >= DOCK_MIN) setPanel(true);
    setError("");
    setRepoPopup(false);
    setOpenMenu(false);
    refreshProjects();
    refreshChats();
  }

  async function openFolderPath(path: string) {
    const opened = await api<{ path: string }>("/api/workspace", { method: "POST", body: JSON.stringify({ path }) });
    const switched = opened.path !== workspace;
    await markOpened(opened.path);
    if (switched) {
      setOpenedFile("");
      setChatId(null);
      setMessages([]);
    }
    setView(mode === "training" ? "experiments" : mode === "dataset" ? "datasets" : "chat");
  }

  async function openFilePath(path: string) {
    const opened = await api<{ path: string; file: string }>("/api/open/file", { method: "POST", body: JSON.stringify({ path }) });
    setOpenedFile(opened.file);
    await markOpened(opened.path);
    openPanelTab("code");
    setView(mode === "training" ? "experiments" : mode === "dataset" ? "datasets" : "chat");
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
      const switched = opened.path !== workspace;
      setOpenedFile("");
      await markOpened(opened.path);
      if (switched) {
        setChatId(null);
        setMessages([]);
      }
      setView(mode === "training" ? "experiments" : mode === "dataset" ? "datasets" : "chat");
    } catch (err) {
      setError((err as Error).message);
    }
  }

  function chooseMode(next: Mode) {
    setMode(next);
    setView("chat");
    setRepoPopup(false);
    setError("");
  }

  function showView(next: View) {
    setView(next);
    setError("");
  }

  async function ensureChat() {
    if (chatId) return chatId;
    const created = await api<ChatItem>("/api/chats", {
      method: "POST",
      body: JSON.stringify({ title: "New chat", mode, model: agentLabel }),
    });
    setChatId(created.id);
    await refreshChats();
    return created.id;
  }

  async function send(text = draft) {
    const question = text.trim();
    if (!question || busy) return;
    setError("");
    if (!canChat) {
      showView("providers");
      setError(t("connectProviderSend"));
      return;
    }
    if (agentLabel !== model) setModel(agentLabel);
    if (!projectOpen) {
      setView("chat");
      setError(t("openProjectFirst"));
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
      await refreshProjects();
      await refreshProviders();
      if (mode === "training") await refreshSide();
      await refreshGit();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  }

  async function openChat(id: string) {
    setError("");
    try {
      const data = await api<{ chat: ChatItem; messages: ChatMessage[] }>(`/api/chats/${id}`);
      if (data.chat.project_path && (!projectOpen || !samePath(data.chat.project_path, workspace))) {
        const switched = !samePath(data.chat.project_path, workspace);
        const opened = await api<{ path: string }>("/api/workspace", { method: "POST", body: JSON.stringify({ path: data.chat.project_path }) });
        if (switched) setOpenedFile("");
        await markOpened(opened.path);
      }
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
    if (!canChat || isConnectProvider(next) || next === connectLabel) {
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
    setError("");
  }

  function renderThread(chat: ChatItem) {
    return (
      <button
        key={chat.id}
        className={`thread mode-${chat.mode} ${view === "chat" && chatId === chat.id ? "active" : ""}`}
        onClick={() => openChat(chat.id)}
      >
        <strong>{isDefaultChatTitle(chat.title) ? t("newChat") : chat.title}</strong>
        <div className="thread-top">
          <span className="proj">
            <i className={`glyph ${chat.mode}`}>{chat.mode === "training" ? "TR" : chat.mode === "dataset" ? "DS" : "PR"}</i>
            {chat.branch ? (
              <span className="branch-pill"><GitBranch size={11} />{chat.branch}</span>
            ) : (
              modes[chat.mode]?.label || chat.mode
            )}
          </span>
          {isConnectProvider(chat.model) ? null : <span>{chatAgentLabel(providers, chat.model, connectLabel)}</span>}
        </div>
      </button>
    );
  }

  return (
    <div
      className={`app mode-${mode} ${docked ? "" : "overlay-panels"} ${sidebar ? "" : "sidebar-collapsed"} ${panelOpen ? "" : "panel-collapsed"}${resizing ? " resizing" : ""}`}
      data-mode={mode}
      style={{ "--sidebar-width": `${sidebarWidth}px`, "--panel-width": `${panelWidth}px` } as CSSProperties}
    >
      {!docked && (sidebar || panelOpen) ? <button className="scrim" type="button" aria-label="Close" onClick={() => { setSidebar(false); setPanel(false); }} /> : null}
      <aside className="sidebar">
        {sidebar ? (
          <ResizeHandle
            side="sidebar"
            width={sidebarWidth}
            min={SIDEBAR_MIN}
            max={SIDEBAR_MAX}
            onResize={resizeSidebar}
            onReset={() => setSidebarPref(null)}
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
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder={t("search")} />
        </label>
        <div className="side-actions">
          <button className="icon-btn" title={t("newChat")} onClick={startChat}>
            <SquarePen size={15} />
          </button>
          <button
            className={`icon-btn ${openMenu ? "on" : ""}`}
            title={t("open")}
            onClick={(event) => {
              event.stopPropagation();
              setOpenMenu((value) => !value);
            }}
          >
            <FolderGit2 size={15} />
          </button>
          <button className="icon-btn" title={t("clearSearch")} onClick={() => setQuery("")}>
            <ListFilter size={15} />
          </button>
          {openMenu ? (
            <div className="side-menu" onClick={(event) => event.stopPropagation()}>
              <button onClick={() => { setOpenMenu(false); pickLocal("folder"); }}>{t("openFolder")}</button>
              <button onClick={() => { setOpenMenu(false); pickLocal("file"); }}>{t("openFile")}</button>
              <button onClick={() => { setOpenMenu(false); setRepoPopup(true); }}>{t("connectRepo")}</button>
            </div>
          ) : null}
        </div>
        <div className="side-scroll">
          {projectGroups.length === 0 && looseChats.length === 0 ? (
            <p className="empty-chats">{t("emptyChats")}</p>
          ) : null}
          {projectGroups.map(({ project, chats: projectChats }) => {
            const active = projectOpen && samePath(project.path, workspace);
            return (
              <div key={project.id} className={`proj-group ${active ? "active" : ""}`}>
                <button className="proj-head" title={project.path} onClick={() => openFolderPath(project.path).catch((err: Error) => setError(err.message))}>
                  <Folder size={14} />
                  <span className="proj-name">{project.name}</span>
                  {active && branch !== "no-git" && branch !== "sem-git" ? (
                    <span className="branch-pill"><GitBranch size={11} />{branch}</span>
                  ) : null}
                </button>
                {projectChats.map((chat) => renderThread(chat))}
                {active && projectChats.length === 0 ? (
                  <button className={`thread thread-new ${view === "chat" && !chatId && active ? "active" : ""}`} onClick={startChat}>
                    <span className="muted"><SquarePen size={12} /> {t("newChat")}</span>
                  </button>
                ) : null}
              </div>
            );
          })}
          {looseChats.length > 0 ? (
            <div className="proj-group">
              <div className="proj-head static"><span className="proj-name">{t("noProject")}</span></div>
              {looseChats.map((chat) => renderThread(chat))}
            </div>
          ) : null}
        </div>
        <div className="sidebar-foot">
          <button className="icon-btn" title={t("settings")} onClick={() => showView("providers")}>
            <Settings size={15} />
          </button>
          <button className={`icon-btn ${view === "pulls" ? "on" : ""}`} title={t("pullRequests")} onClick={() => showView("pulls")}>
            <GitPullRequest size={15} />
          </button>
          <button className={`icon-btn ${view === "issues" ? "on" : ""}`} title={t("issues")} onClick={() => showView("issues")}>
            <CircleDot size={15} />
          </button>
          <div className="usage-strip" aria-label={t("settings")}>
            {usage.map((item) => (
              <span key={item.id} className="usage-ring" title={t("usageOf", { name: item.name, percent: item.percent })}>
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
            <button className="icon-btn" onClick={() => setSidebar((value) => !value)} title={t("sidebar")}>
              <PanelLeft size={15} />
            </button>
            <span className={`proj-ico ${mode}`}>{mode === "training" ? "TR" : mode === "dataset" ? "DS" : "PR"}</span>
            <span className="crumb-name">{projectOpen ? projectName : "StillkCode"}</span>
            <span>/</span>
            <b>{view === "chat" ? modeInfo.label : view === "providers" ? t("settings") : view === "pulls" ? t("pullRequests") : view === "issues" ? t("issues") : view === "datasets" ? t("data") : view === "experiments" ? t("train") : view === "registry" ? t("models") : view === "pipelines" ? t("deploy") : view}</b>
          </div>
          {projectOpen ? (
            <div className="view-switch">
              {([
                ["chat", t("chat")],
                ["datasets", t("data")],
                ["experiments", t("train")],
                ["registry", t("models")],
                ["pipelines", t("deploy")],
              ] as [View, string][]).map(([id, label]) => (
                <button key={id} className={`chip ${view === id ? "on" : ""}`} onClick={() => showView(id)}>{label}</button>
              ))}
            </div>
          ) : null}
          <div className="top-actions">
            <button className={`chip ${view === "providers" ? "on" : ""}`} onClick={() => showView("providers")}>{t("settings")}</button>
            <button className={`icon-btn ${terminal ? "on" : ""}`} onClick={() => setTerminal((value) => !value)} title={t("terminal")}>
              <TerminalSquare size={15} />
            </button>
            {panelAllowed ? (
              <button className={`icon-btn ${panelOpen ? "on" : ""}`} onClick={togglePanel} title={t("panel")}>
                <PanelRight size={15} />
              </button>
            ) : null}
          </div>
        </header>
        {error ? (
          <div className="banner">
            <span>{translateError(error, locale)}</span>
            <button className="icon-btn banner-close" type="button" onClick={() => setError("")} aria-label="Close">
              <X size={14} />
            </button>
          </div>
        ) : null}
        <div className="canvas">
          {view === "chat" ? (
            <div className={`chat-stage ${messages.length === 0 ? "empty" : ""}`}>
              <div className="chat-scroll">
                <div className="chat">
                  {messages.length === 0 && !projectOpen ? (
                    <div className="home">
                      <img src="/mark.svg" alt="" />
                      <h1>{t("homeTitle")}</h1>
                      <p>{t("homeHint")}</p>
                      <div className="mode-grid">
                        {(Object.keys(modes) as Mode[]).map((id) => (
                          <button key={id} className={`mode-card ${id} ${mode === id ? "on" : ""}`} onClick={() => chooseMode(id)}>
                            <strong>{modes[id].label}</strong>
                            <span>{modes[id].hint}</span>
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
                  ) : messages.length === 0 ? (
                    <div className="project-empty">
                      <div className="project-empty-head">
                        <h2>{projectName}</h2>
                        {branch !== "no-git" && branch !== "sem-git" ? (
                          <span className="branch-pill"><GitBranch size={12} />{branchLabel}</span>
                        ) : null}
                      </div>
                      <div className="mode-pills">
                        {(Object.keys(modes) as Mode[]).map((id) => (
                          <button key={id} className={`chip ${mode === id ? "on" : ""}`} onClick={() => chooseMode(id)}>
                            {modes[id].label}
                          </button>
                        ))}
                      </div>
                      <div className="project-facts">
                        <div>
                          <span>{t("branch")}</span>
                          <strong>{branchLabel}</strong>
                        </div>
                        <div>
                          <span>{t("changed")}</span>
                          <strong>{gitFiles.length}</strong>
                        </div>
                        <div>
                          <span>{t("train")}</span>
                          <strong>{latestAccuracy != null ? Number(latestAccuracy).toFixed(3) : latestRun ? latestRun.status : "—"}</strong>
                        </div>
                      </div>
                      <p className="muted project-fact-note">
                        {latestRun
                          ? `${latestRun.name} · ${latestRun.status}${latestRun.started_at ? ` · ${String(latestRun.started_at).replace("T", " ").slice(0, 16)}` : ""}`
                          : t("noRuns")}
                        {gitFiles.length ? ` · ${t("filesChanged", { count: String(gitFiles.length) })}` : ""}
                      </p>
                      {runs.length ? (
                        <div className="project-history">
                          <h3>{t("history")}</h3>
                          {runs.slice(0, 5).map((run) => {
                            const accuracy = [...(run.metrics || [])].reverse().find((metric: { key: string }) => metric.key === "accuracy");
                            return (
                              <div key={run.id} className="runline">
                                <div>
                                  <strong>{run.name}</strong>
                                  <div className="muted">{run.status}{run.started_at ? ` · ${String(run.started_at).replace("T", " ").slice(0, 16)}` : ""}</div>
                                </div>
                                {accuracy ? <span className="run-metric">{Number(accuracy.value).toFixed(3)}</span> : null}
                              </div>
                            );
                          })}
                        </div>
                      ) : null}
                      {gitFiles.length ? (
                        <ul className="plain project-changes">
                          {gitFiles.slice(0, 6).map((file) => <li key={file.path}>{file.status} {file.path}</li>)}
                        </ul>
                      ) : null}
                      <div className="suggests">
                        {modeInfo.suggestions.map((item) => (
                          <button key={item} className="suggest" disabled={!canChat} onClick={() => send(item)}>{item}</button>
                        ))}
                      </div>
                    </div>
                  ) : (
                    <>
                      {!projectOpen ? (
                        <OpenActions onFile={() => pickLocal("file")} onFolder={() => pickLocal("folder")} onRepo={() => setRepoPopup(true)} />
                      ) : null}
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
                    placeholder={canChat ? modeInfo.placeholder : connectLabel}
                    rows={2}
                    onChange={(e) => setDraft(e.target.value)}
                    onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); } }}
                  />
                  <div className="composer-bar">
                    <div className="composer-left">
                      <button className="icon-btn" title={t("openFile")} onClick={() => pickLocal("file")}><Paperclip size={15} /></button>
                    </div>
                    <div className="composer-right">
                      {canChat ? (
                        <select className="model-select" value={agentLabel} onChange={(e) => changeModel(e.target.value)} aria-label={t("chatModel")}>
                          {modelChoices.map((item) => <option key={item}>{item}</option>)}
                        </select>
                      ) : (
                        <button className="model-select model-connect" type="button" onClick={() => showView("providers")} aria-label={t("chatModel")}>
                          {connectLabel}
                        </button>
                      )}
                      <button className="icon-btn" title={t("voice")} type="button"><Mic size={15} /></button>
                      <button className={`send ${canChat && draft.trim() ? "ready" : ""}`} disabled={!canChat} onClick={() => send()}><ArrowUp size={15} /></button>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          ) : null}
          {view === "datasets" ? <DatasetView key={workspace} onError={setError} /> : null}
          {view === "experiments" ? <ExperimentView key={workspace} onError={setError} /> : null}
          {view === "registry" ? <RegistryView key={workspace} onError={setError} /> : null}
          {view === "pipelines" ? <PipelineView key={workspace} onError={setError} /> : null}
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
            onResize={resizePanel}
            onReset={() => setPanelPref(null)}
            onDrag={(active) => setResizing(active ? "panel" : null)}
          />
        ) : null}
          <RightPanel
            tabs={panelTabs}
            tab={panelTab}
            menu={panelMenu}
            projectOpen={projectOpen}
            workspace={workspace}
            openedFile={openedFile}
            branch={branchLabel}
            remote={remote}
            gitFiles={gitFiles}
            channels={channels}
            model={agentLabel}
            onSelectTab={(next) => { setPanelTab(next); setPanelMenu(false); }}
            onOpenTab={openPanelTab}
            onCloseTab={closePanelTab}
            onMenu={() => setPanelMenu((value) => !value)}
            onCloseMenu={() => setPanelMenu(false)}
            onMinimize={() => setPanel(false)}
            onSelectFile={setOpenedFile}
            onOpenFile={(path) => { setOpenedFile(path); openPanelTab("code"); }}
            onGit={refreshGit}
            onError={setError}
            canChat={canChat}
            providerName={agentLabel}
            onNeedProvider={() => showView("providers")}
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

// Matches the desktop window's minimum width, so both sidebars stay docked there.
const DOCK_MIN = 640;
const SIDEBAR_DEFAULT = 280;
const SIDEBAR_MIN = 160;
const SIDEBAR_MAX = 520;
const PANEL_DEFAULT = 292;
const PANEL_MIN = 200;
const PANEL_MAX = 960;

// null means "automatic": the width follows the window size.
function readStoredWidth(key: string, legacyDefault: number, min: number, max: number): number | null {
  const raw = localStorage.getItem(key);
  if (raw == null || raw === "") return null;
  const stored = Number(raw);
  if (!Number.isFinite(stored)) return null;
  // Older builds persisted the default width and widths squeezed to their minimums.
  if (!localStorage.getItem("stillk.dockedPanels") && (stored === legacyDefault || stored <= 180 || (key === "stillk.panelWidth" && stored <= 220))) return null;
  return Math.min(max, Math.max(min, Math.round(stored)));
}

function storeWidth(key: string, width: number | null) {
  localStorage.setItem("stillk.dockedPanels", "1");
  if (width == null) localStorage.removeItem(key);
  else localStorage.setItem(key, String(width));
}

function formatMetrics(metrics: unknown) {
  if (!metrics || typeof metrics !== "object" || Array.isArray(metrics)) return "";
  return Object.entries(metrics as Record<string, unknown>)
    .map(([key, value]) => `${key} ${typeof value === "number" ? value.toFixed(3) : String(value)}`)
    .join(" · ");
}

function defaultSidebar(viewport: number) {
  return Math.round(Math.min(SIDEBAR_DEFAULT, Math.max(200, viewport * 0.23)));
}

function defaultPanel(viewport: number) {
  return Math.round(Math.min(PANEL_DEFAULT, Math.max(PANEL_MIN, viewport * 0.26)));
}

function panelsRoom(viewport: number) {
  const center = Math.round(Math.min(480, Math.max(280, viewport * 0.4)));
  return viewport - center;
}

function clampWidth(width: number, min: number, max: number, viewport: number, otherWidth: number) {
  const room = viewport >= DOCK_MIN ? Math.max(min, panelsRoom(viewport) - otherWidth) : max;
  return Math.min(max, room, Math.max(min, Math.round(width)));
}

function fitPanels(viewport: number, sidebarPref: number | null, panelPref: number | null, sidebarOpen: boolean, panelOpen: boolean) {
  const sidebar = sidebarPref ?? defaultSidebar(viewport);
  const panel = panelPref ?? defaultPanel(viewport);
  if (viewport < DOCK_MIN) return { sidebar, panel };
  const room = panelsRoom(viewport);
  if (!sidebarOpen || !panelOpen) {
    return {
      sidebar: clampWidth(sidebar, SIDEBAR_MIN, SIDEBAR_MAX, viewport, 0),
      panel: clampWidth(panel, PANEL_MIN, PANEL_MAX, viewport, 0),
    };
  }
  const excess = sidebar + panel - room;
  if (excess <= 0) return { sidebar, panel };
  // Shrink both sides in proportion to the slack each has above its minimum.
  const sidebarSlack = sidebar - SIDEBAR_MIN;
  const panelSlack = panel - PANEL_MIN;
  const keep = Math.max(0, 1 - excess / (sidebarSlack + panelSlack));
  return {
    sidebar: SIDEBAR_MIN + Math.floor(sidebarSlack * keep),
    panel: PANEL_MIN + Math.floor(panelSlack * keep),
  };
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
  const { t } = useI18n();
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
      aria-label={side === "sidebar" ? t("resizeLeft") : t("resizeRight")}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={width}
      tabIndex={0}
      title={t("resize")}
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

function panelItems(t: ReturnType<typeof useI18n>["t"]): { id: PanelTab; label: string; key: string }[] {
  return [
    { id: "code", label: t("code"), key: "C" },
    { id: "files", label: t("files"), key: "F" },
    { id: "diff", label: t("diff"), key: "D" },
    { id: "terminal", label: t("terminal"), key: "T" },
    { id: "browser", label: t("browser"), key: "B" },
    { id: "pull", label: t("pullRequest"), key: "P" },
    { id: "linked", label: t("linkedItems"), key: "L" },
    { id: "device", label: t("device"), key: "M" },
    { id: "agents", label: t("agents"), key: "A" },
    { id: "sidechat", label: t("sideChat"), key: "S" },
  ];
}

function RightPanel({
  tabs,
  tab,
  menu,
  projectOpen,
  workspace,
  openedFile,
  branch,
  remote,
  gitFiles,
  channels,
  model,
  onSelectTab,
  onOpenTab,
  onCloseTab,
  onMenu,
  onCloseMenu,
  onMinimize,
  onSelectFile,
  onOpenFile,
  onGit,
  onError,
  canChat,
  providerName,
  onNeedProvider,
}: {
  tabs: PanelTab[];
  tab: PanelTab;
  menu: boolean;
  projectOpen: boolean;
  workspace: string;
  openedFile: string;
  branch: string;
  remote: string | null;
  gitFiles: { path: string; status: string }[];
  channels: { id: string; name: string; status: string }[];
  model: string;
  onSelectTab: (tab: PanelTab) => void;
  onOpenTab: (tab: PanelTab) => void;
  onCloseTab: (tab: PanelTab) => void;
  onMenu: () => void;
  onCloseMenu: () => void;
  onMinimize: () => void;
  onSelectFile: (path: string) => void;
  onOpenFile: (path: string) => void;
  onGit: () => void;
  onError: (value: string) => void;
  canChat: boolean;
  providerName: string;
  onNeedProvider: () => void;
}) {
  const { t } = useI18n();
  const items = panelItems(t);
  const [tree, setTree] = useState<FileNode | null>(null);
  const [diff, setDiff] = useState("");
  const [changes, setChanges] = useState<GitChange[]>([]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [device, setDevice] = useState<{ host: string; os: string; arch: string; workspace: string } | null>(null);
  const [pull, setPull] = useState<{ title: string; url: string; state: string; number: number } | null>(null);
  const [browserUrl, setBrowserUrl] = useState("https://example.com");
  const [sideDraft, setSideDraft] = useState("");
  const [sideMessages, setSideMessages] = useState<string[]>([]);
  const [agentDraft, setAgentDraft] = useState("");
  const [agents, setAgents] = useState<AgentRun[]>([]);
  const [startingAgents, setStartingAgents] = useState(false);
  const finishedAgents = useRef("");
  const tabsRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const strip = tabsRef.current;
    const active = strip?.querySelector<HTMLElement>(".right-tab-item.active");
    if (!strip || !active) return;
    const box = strip.getBoundingClientRect();
    const item = active.getBoundingClientRect();
    if (item.left < box.left) strip.scrollLeft -= box.left - item.left;
    else if (item.right > box.right) strip.scrollLeft += item.right - box.right;
  }, [tab, tabs]);

  useEffect(() => {
    if (!projectOpen) {
      setTree(null);
      setDiff("");
      setChanges([]);
      setPull(null);
      return;
    }
    api<FileNode>("/api/files").then(setTree).catch((err: Error) => onError(err.message));
    api<{ diff: string; files?: GitChange[] }>("/api/git/diff").then((data) => { setDiff(data.diff || ""); setChanges(data.files || []); }).catch((err: Error) => onError(err.message));
    api<{ pull_request: { title: string; url: string; state: string; number: number } | null }>("/api/git/pull-request")
      .then((data) => setPull(data.pull_request))
      .catch((err: Error) => onError(err.message));
  }, [projectOpen, workspace, tab, onError, gitFiles]);

  useEffect(() => {
    api<{ host: string; os: string; arch: string; workspace: string }>("/api/device")
      .then(setDevice)
      .catch((err: Error) => onError(err.message));
  }, [onError, workspace]);

  useEffect(() => {
    if (!projectOpen) {
      setAgents([]);
      return;
    }
    let cancelled = false;
    const load = () => {
      api<AgentRun[]>("/api/agents")
        .then((items) => {
          if (cancelled) return;
          setAgents(items);
          const signature = items.filter((item) => item.status !== "running").map((item) => `${item.id}:${item.files.join(",")}`).join("|");
          if (signature && signature !== finishedAgents.current) {
            finishedAgents.current = signature;
            onGit();
          }
        })
        .catch((err: Error) => onError(err.message));
    };
    load();
    const timer = window.setInterval(load, 1000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [projectOpen, workspace, onError]);

  return (
    <div className="right-panel" onClick={onCloseMenu}>
      <div className="right-head">
        <div className="right-tabs" role="tablist" ref={tabsRef}>
          {tabs.map((id) => {
            const info = items.find((item) => item.id === id);
            if (!info) return null;
            return (
              <div
                key={id}
                role="tab"
                aria-selected={tab === id}
                className={`right-tab-item ${tab === id ? "active" : ""}`}
                onClick={() => onSelectTab(id)}
                onAuxClick={(event) => {
                  if (event.button === 1) {
                    event.preventDefault();
                    onCloseTab(id);
                  }
                }}
              >
                <span className="right-tab-label">{info.label}</span>
                <button
                  type="button"
                  className="right-tab-close"
                  aria-label={`Close ${info.label}`}
                  onClick={(event) => {
                    event.stopPropagation();
                    onCloseTab(id);
                  }}
                >
                  <X size={11} />
                </button>
              </div>
            );
          })}
        </div>
        <div className="right-head-actions">
          <button
            className={`icon-btn ${menu ? "on" : ""}`}
            title={t("panels")}
            onClick={(event) => {
              event.stopPropagation();
              onMenu();
            }}
          >
            <Plus size={15} />
          </button>
          <button className="icon-btn" title={t("minimize")} onClick={onMinimize}>
            <PanelRight size={15} />
          </button>
        </div>
      </div>
      {menu ? (
        <div className="right-menu" onClick={(event) => event.stopPropagation()}>
          {items.map((item) => (
            <button
              key={item.id}
              className={tab === item.id ? "on" : tabs.includes(item.id) ? "opened" : ""}
              onClick={() => onOpenTab(item.id)}
            >
              <span>{item.label}</span>
              <kbd>{item.key}</kbd>
            </button>
          ))}
        </div>
      ) : null}
      <div className={`right-body ${tab === "code" || tab === "terminal" ? "flush" : ""}`}>
        {tab === "code" ? (
          !projectOpen ? (
            <p className="right-empty">{t("openFolderFiles")}</p>
          ) : (
            <CodePane key={workspace} initialFile={openedFile} onSelectFile={onSelectFile} onError={onError} onGit={onGit} />
          )
        ) : null}
        {tab === "diff" ? (
          !projectOpen || (changes.length === 0 && gitFiles.length === 0) ? (
            <p className="right-empty">{t("noChanges")}</p>
          ) : (
            <div className="right-stack">
              <div className="diff-summary">
                <span>{t("filesChanged", { count: String(changes.length || gitFiles.length) })}</span>
                <span className="plus">+{changes.reduce((sum, item) => sum + item.additions, 0)}</span>
                <span className="minus">-{changes.reduce((sum, item) => sum + item.deletions, 0)}</span>
              </div>
              {(changes.length ? changes : gitFiles.map((file) => ({ ...file, additions: 0, deletions: 0, patch: "" }))).map((file) => {
                const open = !!expanded[file.path];
                return (
                  <div key={file.path} className="diff-file">
                    <div className="diff-file-head">
                      <button className="diff-toggle" onClick={() => setExpanded((prev) => ({ ...prev, [file.path]: !open }))}>
                        {open ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                        <span className="diff-status">{file.status}</span>
                        <span className="diff-path" title={file.path}>{file.path}</span>
                      </button>
                      <span className="diff-counts">
                        <span className="plus">+{file.additions}</span>
                        <span className="minus">-{file.deletions}</span>
                      </span>
                      <button className="icon-btn" title={t("open")} onClick={() => onOpenFile(file.path)}><SquarePen size={13} /></button>
                    </div>
                    {open ? (
                      file.patch.trim() ? (
                        <pre className="diff-patch">
                          {file.patch.split("\n").map((line, idx) => (
                            <span key={idx} className={line.startsWith("+") && !line.startsWith("+++") ? "dl-add" : line.startsWith("-") && !line.startsWith("---") ? "dl-del" : line.startsWith("@@") ? "dl-hunk" : ""}>{line}{"\n"}</span>
                          ))}
                        </pre>
                      ) : (
                        <p className="right-empty">{t("noChanges")}</p>
                      )
                    ) : null}
                  </div>
                );
              })}
            </div>
          )
        ) : null}
        {tab === "files" ? (
          !projectOpen || !tree ? (
            <p className="right-empty">{t("openFolderFiles")}</p>
          ) : (
            <PanelFileTree node={tree} openPath={openedFile} onOpen={onOpenFile} />
          )
        ) : null}
        {tab === "terminal" ? <TerminalPane embedded /> : null}
        {tab === "browser" ? (
          <div className="right-stack">
            <input value={browserUrl} onChange={(event) => setBrowserUrl(event.target.value)} />
            <iframe className="right-frame" title={t("browser")} src={browserUrl} />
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
            <p className="right-empty">{projectOpen ? t("noPullOnBranch", { branch, remote: remote ? ` · ${remote}` : "" }) : t("noPullSelection")}</p>
          )
        ) : null}
        {tab === "linked" ? (
          <div className="right-stack">
            <div className="panel-row"><span className="label">{t("model")}</span><span>{isConnectProvider(model) ? t("connectProvider") : model}</span></div>
            <div className="panel-row"><span className="label">{t("branch")}</span><span>{projectOpen ? branch : "—"}</span></div>
            {channels.length === 0 ? <p className="right-empty">{t("noLinked")}</p> : null}
            {channels.map((channel) => (
              <div key={channel.id} className="panel-row"><span className="label">{channel.name}</span><span>{channel.status}</span></div>
            ))}
          </div>
        ) : null}
        {tab === "device" ? (
          <div className="right-stack">
            <div className="panel-row"><span className="label">{t("machine")}</span><span>{device?.host || "—"}</span></div>
            <div className="panel-row"><span className="label">{t("system")}</span><span>{device ? `${device.os} ${device.arch}` : "—"}</span></div>
            <div className="panel-row"><span className="label">{t("workspace")}</span><span>{projectOpen ? (workspace || device?.workspace) : t("none")}</span></div>
          </div>
        ) : null}
        {tab === "agents" ? (
          <div className="right-stack agents-panel">
            {!projectOpen ? <p className="right-empty">{t("openProjectForAgents")}</p> : null}
            {projectOpen && !canChat ? (
              <button className="ghost" type="button" onClick={onNeedProvider}>{t("connectAgentFirst")}</button>
            ) : null}
            {projectOpen && canChat ? (
              <>
                <textarea
                  className="field"
                  value={agentDraft}
                  onChange={(event) => setAgentDraft(event.target.value)}
                  placeholder={t("featureLines")}
                  rows={4}
                />
                <button
                  className="solid"
                  type="button"
                  disabled={startingAgents || !agentDraft.trim()}
                  onClick={async () => {
                    const tasks = agentDraft.split("\n").map((line) => line.trim()).filter(Boolean);
                    if (tasks.length === 0) return;
                    setStartingAgents(true);
                    try {
                      await api("/api/agents", {
                        method: "POST",
                        body: JSON.stringify({ tasks, provider: providerName }),
                      });
                      setAgentDraft("");
                      setAgents(await api<AgentRun[]>("/api/agents"));
                    } catch (err) {
                      onError((err as Error).message);
                    } finally {
                      setStartingAgents(false);
                    }
                  }}
                >{t("runFeatures")}</button>
              </>
            ) : null}
            {agents.length === 0 && projectOpen ? <p className="muted">{t("noAgents")}</p> : null}
            {agents.map((agent) => (
              <article key={agent.id} className="agent-card">
                <div className="agent-card-top">
                  <strong>{agent.title}</strong>
                  <span className={`agent-status ${agent.status}`}>
                    {agent.status === "running" ? t("agentRunning") : agent.status === "done" ? t("agentDone") : t("agentError")}
                  </span>
                </div>
                <div className="muted">{agent.provider}</div>
                {agent.error ? <p className="bad">{agent.error}</p> : null}
                {agent.result ? <pre>{agent.result}</pre> : null}
                {agent.files.length > 0 ? <div className="muted">{agent.files.join(", ")}</div> : null}
              </article>
            ))}
          </div>
        ) : null}
        {tab === "sidechat" ? (
          <div className="right-stack side-chat">
            {sideMessages.length === 0 ? <p className="right-empty">{t("emptySideChat")}</p> : null}
            {sideMessages.map((item, index) => <div key={index} className="change-item">{item}</div>)}
            <input
              value={sideDraft}
              onChange={(event) => setSideDraft(event.target.value)}
              placeholder={t("sideChatNote")}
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

function PanelFileTree({ node, openPath, onOpen }: { node: FileNode; openPath: string; onOpen: (path: string) => void }) {
  return <TreeView node={node} openPath={openPath} onOpen={onOpen} />;
}

function fileIcon(name: string) {
  const ext = name.split(".").pop()?.toLowerCase() || "";
  if (["py", "r", "jl", "rs", "ts", "tsx", "js", "jsx", "sh", "sql", "ipynb"].includes(ext)) return <FileCode2 size={14} className="ti-code" />;
  if (["json", "toml", "yml", "yaml", "ini", "cfg"].includes(ext)) return <FileJson size={14} className="ti-json" />;
  if (["csv", "tsv", "parquet", "xlsx", "xls"].includes(ext)) return <FileSpreadsheet size={14} className="ti-data" />;
  if (["md", "txt", "rst"].includes(ext)) return <FileText size={14} className="ti-text" />;
  if (["joblib", "pkl", "pickle", "pt", "onnx", "h5", "bin", "zip", "gz"].includes(ext)) return <Package size={14} className="ti-bin" />;
  return <File size={14} className="ti-file" />;
}

function ancestorsOf(path: string) {
  const parts = path.split("/").filter(Boolean);
  const out: string[] = [];
  for (let i = 1; i < parts.length; i += 1) out.push(parts.slice(0, i).join("/"));
  return out;
}

function TreeView({ node, openPath, onOpen }: { node: FileNode; openPath: string; onOpen: (path: string) => void }) {
  const [open, setOpen] = useState<Record<string, boolean>>({});
  useEffect(() => {
    if (!openPath) return;
    setOpen((prev) => {
      const next = { ...prev };
      for (const dir of ancestorsOf(openPath)) next[dir] = true;
      return next;
    });
  }, [openPath]);
  const toggle = (path: string) => setOpen((prev) => ({ ...prev, [path]: !prev[path] }));

  function renderNode(item: FileNode, depth: number): ReactNode {
    const pad = { paddingLeft: `${8 + depth * 14}px` } as CSSProperties;
    if (item.kind === "file") {
      return (
        <button key={item.path} className={`tree-row file-row ${openPath === item.path ? "on" : ""}`} style={pad} title={item.path} onClick={() => onOpen(item.path)}>
          <span className="tree-chev" />
          {fileIcon(item.name)}
          <span className="tree-name">{item.name}</span>
        </button>
      );
    }
    const isOpen = !!open[item.path];
    return (
      <div key={item.path} className="tree-dir">
        <button className="tree-row dir-row" style={pad} title={item.path} onClick={() => toggle(item.path)}>
          <span className="tree-chev">{isOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}</span>
          {isOpen ? <FolderOpen size={14} className="ti-folder" /> : <Folder size={14} className="ti-folder" />}
          <span className="tree-name">{item.name}</span>
        </button>
        {isOpen ? (
          <div className="tree-children" style={{ "--guide": `${14 + depth * 14}px` } as CSSProperties}>
            {item.children.map((child) => renderNode(child, depth + 1))}
          </div>
        ) : null}
      </div>
    );
  }

  return <div className="tree">{node.children.map((child) => renderNode(child, 0))}</div>;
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
  const { t, locale, setLocale } = useI18n();
  const [catalog, setCatalog] = useState<{ kind: string; name: string; base_url: string; protocol: string; model: string }[]>([]);
  const [kind, setKind] = useState("openai");
  const [name, setName] = useState("OpenAI");
  const [baseUrl, setBaseUrl] = useState("https://api.openai.com/v1");
  const [apiKey, setApiKey] = useState("");
  const [modelName, setModelName] = useState("gpt-4.1-mini");
  const [protocol, setProtocol] = useState("openai");
  const [checked, setChecked] = useState("");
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
    setName(item.kind === "custom" ? t("customProvider") : item.name);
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
      const checked = await api<{ status: string }>(`/api/providers/${saved.id}/check`, { method: "POST" });
      setStatus(translateError(checked.status, locale));
      setChecked(t("justNow"));
    } catch (err) {
      onError((err as Error).message);
      await onChanged();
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
      setStatus(t("checkProviderFirst"));
      return;
    }
    try {
      const result = await api<{ status: string }>(`/api/providers/${selected.id}/check`, { method: "POST" });
      setStatus(translateError(result.status, locale));
      setChecked(t("justNow"));
    } catch (err) {
      setStatus(translateError((err as Error).message, locale));
      setChecked(t("justNow"));
    }
  }

  return (
    <section className="providers-shell">
      <div className="language-settings">
        <strong>{t("language")}</strong>
        <div className="language-options">
          <button className={`chip ${locale === "en" ? "on" : ""}`} onClick={() => setLocale("en")}>{t("english")}</button>
          <button className={`chip ${locale === "pt" ? "on" : ""}`} onClick={() => setLocale("pt")}>{t("portuguese")}</button>
        </div>
      </div>
      <div className="providers-head">
        <div className="providers-title">
          <h2>{t("settings")}</h2>
          <button className="icon-btn" title={t("addProvider")} onClick={() => applyKind("custom")}><Plus size={15} /></button>
        </div>
        <button className="ghost" onClick={checkSelected}>{checked || t("notChecked")}</button>
      </div>
      <div className="providers-layout">
        <div className="providers-list">
          {rows.map((item) => {
            const saved = providers.find((entry) => entry.kind === item.kind);
            const connected = Boolean(saved && providerReady(saved));
            return (
              <button key={item.kind} className={`provider-item ${kind === item.kind ? "on" : ""}`} onClick={() => applyKind(item.kind)}>
                <ProviderLogo kind={item.kind} />
                <span className="provider-copy">
                  <strong>{saved?.name || (item.kind === "custom" ? t("customProvider") : item.name)}</strong>
                  <small className={connected ? "ok" : ""}>
                    {saved ? (saved.enabled ? (connected ? t("connected") : t("noKey")) : t("disabled")) : t("notConnected")}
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
          <button className="provider-add" onClick={() => applyKind("custom")}>+ {t("addProvider")}</button>
        </div>
        <div className="provider-detail">
          <div className="provider-detail-title">
            <ProviderLogo kind={kind} />
            <h3>{name}</h3>
          </div>
          <div className="detail-block">
            <strong>{t("status")}</strong>
            <p className={selected ? "ok" : ""}>{status || (selected ? t("statusConnected") : t("statusMissing"))}</p>
          </div>
          <label>{t("displayName")}<input value={name} onChange={(event) => setName(event.target.value)} /></label>
          <label>{t("baseUrl")}<input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} placeholder="https://opencode.ai/inference/custom/id" /></label>
          <label>{t("model")}<input value={modelName} onChange={(event) => setModelName(event.target.value)} /></label>
          <label>{t("protocol")}
            <select value={protocol} onChange={(event) => setProtocol(event.target.value)}>
              <option value="openai">{t("openaiCompatible")}</option>
              <option value="anthropic">Anthropic</option>
            </select>
          </label>
          <div className="detail-block">
            <strong>{t("account")}</strong>
            <p>{t("keyHint")}</p>
            <input type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={selected?.has_key ? t("savedKey") : t("pasteKey")} />
          </div>
          <div className="row">
            <button className="solid" onClick={save}>{t("connect")}</button>
            {selected ? <button className="ghost" onClick={() => activate(selected.id, selected.name)}>{selected.active ? t("active") : t("useInChat")}</button> : null}
            {selected ? <button className="ghost" onClick={() => remove(selected.id)}>{t("remove")}</button> : null}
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
  const { t, locale } = useI18n();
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
        <h2>{kind === "pulls" ? t("pullRequests") : t("issues")}</h2>
      </div>
      {busy ? <p className="muted">{t("loading")}</p> : null}
      {!busy && !configured ? (
        <div className="activity-empty">
          <p>{t("noEnvironment", { kind: kind === "pulls" ? t("thePullRequests") : t("theIssues") })}</p>
          <button className="chip" onClick={onConfigure}>{t("configureEnvironment")}</button>
        </div>
      ) : null}
      {!busy && configured && items.length === 0 ? (
        <p className="muted">{kind === "pulls" ? t("noPullsFound") : t("noIssuesFound")}</p>
      ) : null}
      {errors.map((item) => <p key={item} className="muted">{translateError(item, locale)}</p>)}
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
  const { t } = useI18n();
  return (
    <div className="open-actions">
      <div className="open-row">
        <button className="chip" onClick={onFile}>{t("openFile")}</button>
        <button className="chip" onClick={onFolder}>{t("openFolder")}</button>
        <button className="chip" onClick={onRepo}>{t("connectRepo")}</button>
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
  const { t } = useI18n();
  const hosts = [
    { kind: "github", name: "GitHub", hint: t("githubHint") },
    { kind: "gitlab", name: "GitLab", hint: t("gitlabHint") },
    { kind: "bitbucket", name: "Bitbucket", hint: t("bitbucketHint") },
    { kind: "azure", name: "Azure DevOps", hint: t("azureHint") },
    { kind: "url", name: t("gitUrl"), hint: t("gitUrlHint") },
  ];
  const [kind, setKind] = useState("github");
  const [org, setOrg] = useState("");
  const [url, setUrl] = useState("");
  const [saved, setSaved] = useState<RepoHost[]>([]);
  const [repos, setRepos] = useState<RemoteRepo[]>([]);
  const [hostId, setHostId] = useState("");
  const [busy, setBusy] = useState(false);
  const [authId, setAuthId] = useState("");
  const selected = hosts.find((item) => item.kind === kind);

  useEffect(() => {
    api<RepoHost[]>("/api/repos/hosts").then(setSaved).catch((err: Error) => onError(err.message));
  }, [onError]);

  useEffect(() => {
    if (!authId) return;
    let cancelled = false;
    const timer = window.setInterval(() => {
      api<{ status: string; error: string; host?: RepoHost | null }>(`/api/repos/oauth/${authId}`)
        .then(async (session) => {
          if (cancelled || session.status === "pending") return;
          window.clearInterval(timer);
          setAuthId("");
          setBusy(false);
          if (session.status !== "done" || !session.host) {
            onError(session.error || "autorização cancelada");
            return;
          }
          setHostId(session.host.id);
          setSaved(await api<RepoHost[]>("/api/repos/hosts"));
          setRepos(await api<RemoteRepo[]>(`/api/repos/hosts/${session.host.id}/repos`));
        })
        .catch((err: Error) => {
          if (cancelled) return;
          window.clearInterval(timer);
          setAuthId("");
          setBusy(false);
          onError(err.message);
        });
    }, 1000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [authId, onError]);

  async function connectHost() {
    setBusy(true);
    try {
      const base = kind === "azure" ? `https://dev.azure.com/${org.trim()}` : undefined;
      const session = await api<{ id: string }>("/api/repos/oauth/start", {
        method: "POST",
        body: JSON.stringify({ kind, base_url: base, name: selected?.name }),
      });
      setAuthId(session.id);
    } catch (err) {
      setBusy(false);
      onError((err as Error).message);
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
        <h2>{t("connectRepository")}</h2>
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
            <button className="solid" onClick={() => onConnect(url)}>{t("connect")}</button>
          </div>
        ) : (
          <>
            {kind === "azure" ? <input value={org} onChange={(event) => setOrg(event.target.value)} placeholder={t("organization")} /> : null}
            <p className="muted">{t("authorizeHint")}</p>
            <button className="solid" disabled={busy} onClick={connectHost}>{busy ? t("waitingAuth", { name: selected?.name || kind }) : t("authorizeAndList")}</button>
            {authId ? <button className="ghost" onClick={() => api(`/api/repos/oauth/${authId}/open`, { method: "POST" }).catch((err: Error) => onError(err.message))}>{t("openAgain", { name: selected?.name || kind })}</button> : null}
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
              <span className="muted">{repo.private ? t("privateRepo") : t("publicRepo")}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

const BINARY_EXTS = new Set([
  "joblib", "pkl", "pickle", "pt", "pth", "onnx", "h5", "hdf5", "bin",
  "zip", "gz", "tar", "png", "jpg", "jpeg", "gif", "webp", "ico", "pdf",
  "parquet", "db", "sqlite", "sqlite3", "pyc", "so", "dylib", "dll", "exe",
]);

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function firstReadableFile(node: FileNode): string | null {
  const preferred = ["README.md", "readme.md", "train.py", "main.py", "app.py"];
  for (const name of preferred) {
    const match = node.children.find((child) => child.kind === "file" && child.name === name);
    if (match) return match.path;
  }
  let fallback: string | null = null;
  function walk(item: FileNode): string | null {
    if (item.kind === "file") {
      if (!fallback) fallback = item.path;
      const ext = item.name.includes(".") ? item.name.split(".").pop()?.toLowerCase() || "" : "";
      if (!BINARY_EXTS.has(ext)) return item.path;
      return null;
    }
    for (const child of item.children) {
      const found = walk(child);
      if (found) return found;
    }
    return null;
  }
  return walk(node) || fallback;
}

function CodePane({
  initialFile,
  onSelectFile,
  onError,
  onGit,
}: {
  initialFile: string;
  onSelectFile: (path: string) => void;
  onError: (value: string) => void;
  onGit: () => void;
}) {
  const { t } = useI18n();
  const [tree, setTree] = useState<FileNode | null>(null);
  const [showTree, setShowTree] = useState(false);
  const [openPath, setOpenPath] = useState(initialFile);
  const [content, setContent] = useState("");
  const [binary, setBinary] = useState(false);
  const [truncated, setTruncated] = useState(false);
  const [fileSize, setFileSize] = useState<number | null>(null);
  const [language, setLanguage] = useState("python");
  const [notebooks, setNotebooks] = useState<string[]>([]);
  const [notebook, setNotebook] = useState<{ path: string; cells: { index: number; cell_type: string; source: string; outputs: string[] }[] } | null>(null);
  const [tab, setTab] = useState<"editor" | "notebook">("editor");
  const tabRef = useRef(tab);
  tabRef.current = tab;
  const openPathRef = useRef(openPath);
  openPathRef.current = openPath;
  const didMountRef = useRef(false);

  async function refresh(): Promise<FileNode | null> {
    try {
      const [files, nbs] = await Promise.all([
        api<FileNode>("/api/files"),
        api<string[]>("/api/notebooks"),
      ]);
      setTree(files);
      setNotebooks(nbs);
      onGit();
      return files;
    } catch (err) {
      onError((err as Error).message);
      return null;
    }
  }

  async function openFile(path: string, initial = false, fallbackTree?: FileNode | null) {
    if (!path) return;
    try {
      if (path.endsWith(".ipynb")) {
        const nb = await api<typeof notebook>(`/api/notebooks/load?path=${encodeURIComponent(path)}`);
        setNotebook(nb);
        setTab("notebook");
        onError("");
        return;
      }
      const file = await api<{
        path: string;
        content: string;
        language?: string;
        binary?: boolean;
        truncated?: boolean;
        size?: number;
      }>(`/api/files/read?path=${encodeURIComponent(path)}`);
      openPathRef.current = file.path;
      setOpenPath(file.path);
      setBinary(!!file.binary);
      setTruncated(!!file.truncated);
      setFileSize(typeof file.size === "number" ? file.size : null);
      setContent(file.content);
      setLanguage(file.language || "plaintext");
      onSelectFile(file.path);
      onError("");
      if (!initial || tabRef.current === "editor") setTab("editor");
    } catch (err) {
      if (initial) {
        const fallback = fallbackTree ? firstReadableFile(fallbackTree) : null;
        if (fallback && fallback !== path) {
          await openFile(fallback, false);
          return;
        }
        openPathRef.current = "";
        setOpenPath("");
        setContent("");
        setBinary(false);
        setTruncated(false);
        setFileSize(null);
        onSelectFile("");
        return;
      }
      onError((err as Error).message);
    }
  }

  useEffect(() => {
    let cancelled = false;
    refresh().then((files) => {
      if (cancelled) return;
      if (initialFile) {
        openFile(initialFile, true, files);
      } else if (files) {
        const first = firstReadableFile(files);
        if (first) openFile(first, true, files);
      }
    });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!didMountRef.current) {
      didMountRef.current = true;
      return;
    }
    if (initialFile && initialFile !== openPathRef.current) {
      openFile(initialFile, true);
    }
  }, [initialFile]);

  return (
    <section className="code-pane">
      <div className="code-pane-bar">
        <button
          className={`icon-btn ${showTree ? "on" : ""}`}
          title={t("files")}
          onClick={() => setShowTree((value) => !value)}
        >
          <Folder size={13} />
        </button>
        <button className={`chip code-file-chip ${tab === "editor" ? "on" : ""}`} title={openPath} onClick={() => setTab("editor")}>
          {openPath || t("noFiles")}
        </button>
        <button
          className={`chip ${tab === "notebook" ? "on" : ""}`}
          onClick={() => {
            setTab("notebook");
            if (!notebook && notebooks[0]) openFile(notebooks[0]);
          }}
        >
          {t("notebooks")}
        </button>
        <button
          className="ghost"
          disabled={!openPath || binary || truncated}
          onClick={async () => {
            try {
              await api("/api/files/write", { method: "POST", body: JSON.stringify({ path: openPath, content }) });
              onGit();
            } catch (err) {
              onError((err as Error).message);
            }
          }}
        >
          {t("save")}
        </button>
      </div>
      {showTree ? (
        <div className="code-tree-drawer">
          <div className="toolbar">
            <strong>{t("files")}</strong>
            <button className="ghost" onClick={() => refresh()}>{t("refresh")}</button>
          </div>
          {tree ? (
            <FileTree node={tree} openPath={openPath} onOpen={(path) => { openFile(path); setShowTree(false); }} />
          ) : (
            <p className="muted">{t("noFiles")}</p>
          )}
        </div>
      ) : null}
      <div className="code-pane-body">
        {tab === "editor" && !openPath ? (
          <div className="binary-note">{t("noFiles")}</div>
        ) : tab === "editor" && binary ? (
          <div className="binary-note">
            {fileSize != null ? t("binaryFileSize", { size: formatBytes(fileSize) }) : t("binaryFile")}
          </div>
        ) : tab === "editor" ? (
          <div className="editor-wrap">
            {truncated ? (
              <div className="preview-note">
                {t("largeFilePreview", { size: formatBytes(fileSize ?? 0) })}
              </div>
            ) : null}
            <div className="editor-host">
              <Editor
                height="100%"
                theme="vs-dark"
                language={language === "python" || language === "r" ? language : "plaintext"}
                value={content}
                onChange={(value) => { if (!truncated) setContent(value ?? ""); }}
                options={{ fontSize: 13, minimap: { enabled: false }, automaticLayout: true, padding: { top: 12 }, readOnly: truncated }}
              />
            </div>
          </div>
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
                      {t("runCell")}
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
  return <TreeView node={node} openPath={openPath} onOpen={onOpen} />;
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
  const { t } = useI18n();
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
    onError("");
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
      {datasets.length === 0 ? <p className="muted">{t("noDatasets")}</p> : null}
      <div className="grid2">
        <article className="card"><h2>DataFrame</h2>{table ? <DataTable table={table} /> : null}</article>
        <article className="card">
          <h2>{t("nullsStats")}</h2>
          {profile ? (
            <TableScroll>
              <table className="num-table">
                <thead><tr><th>{t("column")}</th><th>{t("type")}</th><th className="num">{t("nulls")}</th><th className="num">{t("mean")}</th><th className="num">{t("deviation")}</th></tr></thead>
                <tbody>
                  {profile.columns_profile.map((col: any) => (
                    <tr key={col.name}>
                      <td>{col.name}</td><td>{col.dtype}</td>
                      <td className="num">{col.nulls} ({Math.round(col.null_ratio * 100)}%)</td>
                      <td className="num">{col.mean?.toFixed?.(3) ?? "—"}</td>
                      <td className="num">{col.std?.toFixed?.(3) ?? "—"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </TableScroll>
          ) : null}
        </article>
        <article className="card">
          <h2>{t("correlation")}</h2>
          {corr ? (
            <TableScroll>
              <table className="num-table">
                <thead><tr><th></th>{corr.columns.map((name: string) => <th key={name} className="num">{breakableName(name)}</th>)}</tr></thead>
                <tbody>
                  {corr.columns.map((row: string, i: number) => (
                    <tr key={row}>
                      <th>{row}</th>
                      {corr.values[i].map((value: number | null, j: number) => (
                        <td key={j} className="num">{value == null ? "—" : value.toFixed(2)}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </TableScroll>
          ) : null}
        </article>
        <article className="card">
          <h2>{t("distribution")}</h2>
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
                <XAxis dataKey="name" stroke="#8f8f8f" minTickGap={20} tick={{ fontSize: 11 }} />
                <YAxis stroke="#8f8f8f" />
                <Tooltip />
                <Bar dataKey="count" fill="#9aa3b2" />
              </BarChart>
            </ResponsiveContainer>
          </div>
          <ul className="plain">
            {outliers.slice(0, 8).map((hit, idx) => <li key={idx}>{t("row")} {hit.row} · {hit.column} = {hit.value}</li>)}
          </ul>
        </article>
      </div>
      <article className="card">
        <h2>{t("sqlDatabases")}</h2>
        <div className="row sql-form">
          <select value={engine} onChange={(e) => setEngine(e.target.value)}>
            <option value="postgres">PostgreSQL</option>
            <option value="mysql">MySQL</option>
          </select>
          <input className="sql-url" value={url} onChange={(e) => setUrl(e.target.value)} spellCheck={false} />
        </div>
        <textarea className="field" value={query} onChange={(e) => setQuery(e.target.value)} />
        <button className="solid" onClick={async () => {
          try { setTable(await api<Table>("/api/sql/query", { method: "POST", body: JSON.stringify({ engine, url, query }) })); }
          catch (err) { onError((err as Error).message); }
        }}>{t("runQuery")}</button>
      </article>
    </section>
  );
}

function numericColumn(table: Table, index: number) {
  return table.rows.some((row) => {
    const cell = row[index];
    if (cell == null || cell === "") return false;
    return typeof cell === "number" || (typeof cell === "string" && cell.trim() !== "" && !Number.isNaN(Number(cell)));
  });
}

function breakableName(name: string) {
  return name.split("_").map((part, index, parts) => (
    <span key={index}>{part}{index < parts.length - 1 ? <>_<wbr /></> : null}</span>
  ));
}

function DataTable({ table }: { table: Table }) {
  const numeric = table.columns.map((_, index) => numericColumn(table, index));
  return (
    <TableScroll className="scroll">
      <table className="num-table">
        <thead><tr>{table.columns.map((col, index) => <th key={col} className={numeric[index] ? "num" : ""}>{breakableName(col)}</th>)}</tr></thead>
        <tbody>
          {table.rows.slice(0, 40).map((row, idx) => (
            <tr key={idx}>{row.map((cell, cidx) => <td key={cidx} className={`${numeric[cidx] ? "num" : ""} ${cell == null ? "null" : ""}`.trim()}>{cell ?? "null"}</td>)}</tr>
          ))}
        </tbody>
      </table>
    </TableScroll>
  );
}

function TableScroll({ children, className = "" }: { children: ReactNode; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ left: false, right: false });
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const sync = () => {
      const left = el.scrollLeft > 2;
      const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 2;
      setEdges((prev) => (prev.left === left && prev.right === right ? prev : { left, right }));
    };
    sync();
    const frame = requestAnimationFrame(sync);
    el.addEventListener("scroll", sync, { passive: true });
    const observer = new ResizeObserver(sync);
    observer.observe(el);
    if (el.firstElementChild) observer.observe(el.firstElementChild);
    return () => {
      cancelAnimationFrame(frame);
      el.removeEventListener("scroll", sync);
      observer.disconnect();
    };
  });
  return (
    <div className={`table-frame ${edges.left ? "can-left" : ""} ${edges.right ? "can-right" : ""}`.trim()}>
      <div ref={ref} className={`table-scroll ${className}`.trim()}>{children}</div>
    </div>
  );
}

function ExperimentView({ onError }: { onError: (value: string) => void }) {
  const { t } = useI18n();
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
        <button className="ghost" onClick={() => refresh()}>{t("refreshRuns")}</button>
        <button className="solid" onClick={async () => { try { await api("/api/train/sample", { method: "POST" }); await refresh(); } catch (err) { onError((err as Error).message); } }}>{t("newTraining")}</button>
      </div>
      <div className="grid2 train-grid">
        <article className="card history-card">
          <h2>{t("history")}</h2>
          {runs.length === 0 ? <p className="muted">{t("noRuns")}</p> : null}
          {runs.map((run) => {
            const accuracy = [...(run.metrics || [])].reverse().find((metric: { key: string }) => metric.key === "accuracy");
            return (
              <div key={run.id} className="runline">
                <div>
                  <strong>{run.name}</strong>
                  <div className="muted">{run.status}{run.started_at ? ` · ${String(run.started_at).replace("T", " ").slice(0, 16)}` : ""}</div>
                </div>
                {accuracy ? <span className="run-metric">{Number(accuracy.value).toFixed(3)}</span> : null}
              </div>
            );
          })}
        </article>
        <article className="card chart-card">
          <h2>{t("lossAccuracy")}</h2>
          <div className="chart tall">
            <ResponsiveContainer width="100%" height={280}>
              <LineChart data={chart} margin={{ top: 8, right: 12, left: 0, bottom: 4 }}>
                <CartesianGrid stroke="#222" />
                <XAxis dataKey="step" stroke="#8f8f8f" minTickGap={28} interval="preserveStartEnd" tick={{ fontSize: 11 }} />
                <YAxis stroke="#8f8f8f" width={36} tick={{ fontSize: 11 }} />
                <Tooltip />
                <Legend />
                {keys.map((key, idx) => <Line key={key} type="monotone" dataKey={key} stroke={["#e6e8ec", "#c4b48a", "#8fbfa3", "#c98989"][idx % 4]} strokeDasharray={key.endsWith("accuracy") ? "6 4" : undefined} dot={false} />)}
              </LineChart>
            </ResponsiveContainer>
          </div>
        </article>
      </div>
    </section>
  );
}

function RegistryView({ onError }: { onError: (value: string) => void }) {
  const { t, locale } = useI18n();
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
      <div className="toolbar">
        <button className="ghost" onClick={() => refresh()}>{t("refreshRegistry")}</button>
      </div>
      {models.length === 0 ? <p className="muted">{t("noModels")}</p> : null}
      {models.map((item) => (
        <article className="card" key={item.id}>
          <h2>{item.name} · {item.task}</h2>
          <TableScroll>
          <table className="model-table">
            <thead><tr><th>{t("version")}</th><th>{t("stage")}</th><th>{t("metrics")}</th><th>{t("artifact")}</th><th className="model-actions"></th></tr></thead>
            <tbody>
              {item.versions.map((version: any) => (
                <tr key={version.id}>
                  <td data-label={t("version")}>v{version.version}</td>
                  <td data-label={t("stage")}>{version.stage}</td>
                  <td className="metrics-cell" data-label={t("metrics")}>{formatMetrics(version.metrics)}</td>
                  <td data-label={t("artifact")}>{version.artifact_path}</td>
                  <td className="model-actions">
                    <button className="ghost" onClick={async () => { await api(`/api/models/${item.id}/versions/${version.version}/stage`, { method: "POST", body: JSON.stringify({ stage: "production" }) }); await refresh(); }}>{t("production")}</button>
                    <button className="ghost" onClick={async () => { await api(`/api/models/${item.id}/versions/${version.version}/export`, { method: "POST", body: JSON.stringify({ dest: `artifacts/${item.name}-v${version.version}.json` }) }); }}>{t("export")}</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          </TableScroll>
        </article>
      ))}
      <article className="card">
        <h2>{t("compareVersions")}</h2>
        <div className="grid2">
          <pre>{JSON.stringify(versions[0]?.metrics ?? {}, null, 2)}</pre>
          <pre>{JSON.stringify(versions[1]?.metrics ?? versions[0]?.metrics ?? {}, null, 2)}</pre>
        </div>
      </article>
      <article className="card">
        <h2>{t("changeHistory")}</h2>
        <ul className="plain">{history.map((event) => <li key={event.id}>{event.action} · {translateError(event.detail, locale)}</li>)}</ul>
      </article>
    </section>
  );
}

function PipelineView({ onError }: { onError: (value: string) => void }) {
  const { t } = useI18n();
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
          <h2>{t("pipelines")}</h2>
          {pipelines.length === 0 ? <p className="muted">{t("noPipelines")}</p> : null}
          {pipelines.map((pipeline) => (
            <div key={pipeline.id} className="runline">
              <div><strong>{pipeline.name}</strong><div className="muted">{pipeline.schedule || "manual"}</div></div>
              <button className="solid" onClick={async () => {
                try {
                  const result = await api<{ log: string }>(`/api/pipelines/${pipeline.id}/run`, { method: "POST" });
                  setLog(result.log);
                  await refresh();
                } catch (err) { onError((err as Error).message); }
              }}>{t("run")}</button>
            </div>
          ))}
          {log ? <pre>{log}</pre> : null}
        </article>
        <article className="card">
          <h2>{t("deployInfer")}</h2>
          <button className="solid" onClick={async () => {
            const model = models[0];
            const version = model?.versions?.[0];
            if (!model || !version) { onError(t("registerModelFirst")); return; }
            await api("/api/deployments", { method: "POST", body: JSON.stringify({ model_id: model.id, version: version.version, name: `${model.name}-api` }) });
            await refresh();
          }}>{t("publishLatest")}</button>
          <div className="deploy-list">
            {deployments.map((item) => (
              <div key={item.id} className="runline">
                <div>
                  <strong>{item.name}</strong>
                  <div className="muted">v{item.version} · {item.endpoint}{item.created_at ? ` · ${String(item.created_at).replace("T", " ").slice(0, 16)}` : ""}</div>
                </div>
                <span>{item.status}</span>
              </div>
            ))}
          </div>
          <textarea className="field" value={features} onChange={(e) => setFeatures(e.target.value)} />
          <button className="ghost" onClick={async () => {
            const deployment = deployments[0];
            if (!deployment) { onError(t("publishFirst")); return; }
            try { setInferOut(JSON.stringify(await api(`/api/infer/${deployment.id}`, { method: "POST", body: features }), null, 2)); }
            catch (err) { onError((err as Error).message); }
          }}>{t("infer")}</button>
          {inferOut ? <pre>{inferOut}</pre> : null}
        </article>
        <article className="card">
          <h2>{t("dataDrift")}</h2>
          <button className="ghost" onClick={async () => {
            try {
              setDrift(await api("/api/drift/check", { method: "POST", body: JSON.stringify({ deployment_id: deployments[0]?.id, baseline: "data/iris.csv", current: "data/iris-current.csv" }) }));
            } catch (err) { onError((err as Error).message); }
          }}>{t("compareDrift")}</button>
          {drift ? <pre>{JSON.stringify(drift, null, 2)}</pre> : null}
        </article>
      </div>
    </section>
  );
}
