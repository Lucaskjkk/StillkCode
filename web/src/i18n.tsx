import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

export type Locale = "en" | "pt";

const en = {
  settings: "Settings",
  language: "Language",
  english: "English",
  portuguese: "Português",
  search: "Search",
  newChat: "New chat",
  open: "Open",
  clearSearch: "Clear search",
  emptyChats: "No chats yet. History appears after the client API saves a conversation.",
  providers: "Providers",
  pullRequests: "Pull requests",
  issues: "Issues",
  usageOf: "{name}: {percent}%",
  sidebar: "Sidebar",
  terminal: "Terminal",
  panel: "Panel",
  chat: "Chat",
  code: "Code",
  data: "Data",
  train: "Train",
  models: "Models",
  deploy: "Deploy",
  homeTitle: "What should we open?",
  homeHint: "Choose a mode. Chat suggestions change with the selection.",
  project: "Project",
  projectHint: "Open code, Git, and the environment",
  projectPlaceholder: "Ask about the project, files, or Git",
  projectSuggest1: "Where is train.py?",
  projectSuggest2: "How do I create the venv?",
  projectSuggest3: "Which files changed?",
  training: "Training",
  trainingHint: "Runs, metrics, and the model",
  trainingPlaceholder: "Ask about training, loss, or the model",
  trainingSuggest1: "Train the sample and show accuracy",
  trainingSuggest2: "Compare the latest runs",
  trainingSuggest3: "Explain this training loss",
  dataset: "Dataset",
  datasetHint: "Tables, nulls, and outliers",
  datasetPlaceholder: "Ask about columns, nulls, or outliers",
  datasetSuggest1: "What is the profile of iris.csv?",
  datasetSuggest2: "Where are the outliers?",
  datasetSuggest3: "Show feature correlation",
  connectProvider: "Connect a provider",
  connectProviderSend: "Connect a provider to send messages.",
  openProjectFirst: "Open a file, a folder, or connect a repository.",
  chatModel: "Chat model",
  voice: "Voice",
  openFile: "Open file",
  openFolder: "Open folder",
  connectRepo: "Connect repo",
  resize: "Resize",
  resizeLeft: "Resize left sidebar",
  resizeRight: "Resize right sidebar",
  panels: "Panels",
  minimize: "Minimize",
  browser: "Browser",
  files: "Files",
  diff: "Diff",
  pullRequest: "Pull request",
  linkedItems: "Linked items",
  device: "Device",
  agents: "Subagents",
  sideChat: "Side chat",
  noChanges: "No changes in this selection.",
  openFolderFiles: "Open a folder to see files.",
  noPullOnBranch: "No pull request on {branch}{remote}.",
  noPullSelection: "No pull request in this selection.",
  model: "Model",
  branch: "Branch",
  noLinked: "No linked items.",
  machine: "Machine",
  system: "System",
  workspace: "Workspace",
  none: "none",
  noAgents: "No subagents in this session.",
  emptySideChat: "Side chat is empty.",
  sideChatNote: "Side chat note",
  addProvider: "Add provider",
  notChecked: "not checked yet",
  justNow: "just now",
  checkProviderFirst: "Connect the provider to verify it.",
  connected: "Connected",
  noKey: "No key",
  disabled: "Off",
  notConnected: "Not connected",
  status: "Status",
  statusConnected: "Connected. The key stays on the server.",
  statusMissing: "Not connected. Enter the key and connect.",
  displayName: "Display name",
  baseUrl: "Base URL",
  protocol: "Protocol",
  openaiCompatible: "OpenAI compatible",
  account: "Account",
  keyHint: "The API key stays on the server and is not shown again.",
  savedKey: "saved key",
  pasteKey: "paste the API key",
  connect: "Connect",
  active: "Active",
  useInChat: "Use in chat",
  remove: "Remove",
  customProvider: "Custom",
  loading: "Loading…",
  noEnvironment: "No environment configured. Connect GitHub, Bitbucket, or another service to see {kind}.",
  thePullRequests: "pull requests",
  theIssues: "issues",
  configureEnvironment: "Configure environment",
  noPullsFound: "No pull requests found.",
  noIssuesFound: "No issues found.",
  connectRepository: "Connect repository",
  githubHint: "Authorize in the browser",
  gitlabHint: "Authorize in the browser",
  bitbucketHint: "Authorize in the browser",
  azureHint: "Authorize and choose the organization",
  gitUrl: "Git URL",
  gitUrlHint: "Clone directly by URL",
  organization: "Organization",
  accessToken: "Access token",
  connecting: "Connecting...",
  connectAndList: "Connect and list repos",
  authorizeAndList: "Authorize and list repos",
  authorizeHint: "The provider page opens so you can authorize access.",
  waitingAuth: "Waiting for authorization on {name}…",
  openAgain: "Open {name} again",
  privateRepo: "private",
  publicRepo: "public",
  refresh: "Refresh",
  noFiles: "no files",
  venvMissing: "venv not created yet",
  createVenv: "Create venv",
  install: "Install",
  notebooks: "Notebooks",
  save: "Save",
  trainSample: "Train sample",
  runCell: "Run cell",
  nullsStats: "Nulls and statistics",
  column: "column",
  type: "type",
  nulls: "nulls",
  mean: "mean",
  deviation: "deviation",
  correlation: "Correlation",
  distribution: "Distribution and outliers",
  row: "row",
  runQuery: "Run query",
  refreshRuns: "Refresh runs",
  newTraining: "New training",
  history: "History",
  lossAccuracy: "Loss and accuracy",
  refreshRegistry: "Refresh registry",
  version: "version",
  stage: "stage",
  metrics: "metrics",
  artifact: "artifact",
  production: "Production",
  export: "Export",
  compareVersions: "Compare versions",
  changeHistory: "Change history",
  pipelines: "Pipelines",
  run: "Run",
  deployInfer: "Deploy and inference",
  registerModelFirst: "register a model before deploy",
  publishLatest: "Publish latest version",
  publishFirst: "publish a model first",
  infer: "Infer",
  compareDrift: "Compare baseline and production",
  sqlDatabases: "PostgreSQL and MySQL",
  dataDrift: "Data drift",
  noGit: "no git",
  connectedStatus: "connected",
} as const;

export type MessageKey = keyof typeof en;

const pt: Record<MessageKey, string> = {
  settings: "Configurações",
  language: "Idioma",
  english: "English",
  portuguese: "Português",
  search: "Buscar",
  newChat: "Novo chat",
  open: "Abrir",
  clearSearch: "Limpar busca",
  emptyChats: "Nenhum chat ainda. O histórico aparece quando a API do cliente gravar uma conversa.",
  providers: "Providers",
  pullRequests: "Pull requests",
  issues: "Issues",
  usageOf: "{name}: {percent}%",
  sidebar: "Barra lateral",
  terminal: "Terminal",
  panel: "Painel",
  chat: "Chat",
  code: "Código",
  data: "Dados",
  train: "Treino",
  models: "Modelos",
  deploy: "Deploy",
  homeTitle: "O que vamos abrir?",
  homeHint: "Escolha um modo. As sugestões do chat mudam com a seleção.",
  project: "Projeto",
  projectHint: "Abrir código, Git e ambiente",
  projectPlaceholder: "Pergunte sobre o projeto, arquivos ou Git",
  projectSuggest1: "Onde está o train.py?",
  projectSuggest2: "Como crio o venv?",
  projectSuggest3: "Quais arquivos mudaram?",
  training: "Treinamento",
  trainingHint: "Runs, métricas e modelo",
  trainingPlaceholder: "Pergunte sobre treino, loss ou o modelo",
  trainingSuggest1: "Treine a amostra e mostre a accuracy",
  trainingSuggest2: "Compare os últimos runs",
  trainingSuggest3: "Explique a loss deste treino",
  dataset: "Dataset",
  datasetHint: "Tabelas, nulos e outliers",
  datasetPlaceholder: "Pergunte sobre colunas, nulos ou outliers",
  datasetSuggest1: "Qual o perfil do iris.csv?",
  datasetSuggest2: "Onde estão os outliers?",
  datasetSuggest3: "Mostre a correlação das features",
  connectProvider: "Conecte um provedor",
  connectProviderSend: "Conecte um provedor para enviar mensagens.",
  openProjectFirst: "Abra um arquivo, uma pasta ou conecte um repositório.",
  chatModel: "Modelo do chat",
  voice: "Voz",
  openFile: "Abrir arquivo",
  openFolder: "Abrir pasta",
  connectRepo: "Conectar repo",
  resize: "Redimensionar",
  resizeLeft: "Redimensionar barra esquerda",
  resizeRight: "Redimensionar barra direita",
  panels: "Painéis",
  minimize: "Minimizar",
  browser: "Navegador",
  files: "Arquivos",
  diff: "Diff",
  pullRequest: "Pull request",
  linkedItems: "Itens ligados",
  device: "Dispositivo",
  agents: "Subagentes",
  sideChat: "Chat lateral",
  noChanges: "Nenhuma alteração nesta seleção.",
  openFolderFiles: "Abra uma pasta para ver os arquivos.",
  noPullOnBranch: "Nenhum pull request em {branch}{remote}.",
  noPullSelection: "Nenhum pull request nesta seleção.",
  model: "Modelo",
  branch: "Branch",
  noLinked: "Nenhum item ligado.",
  machine: "Máquina",
  system: "Sistema",
  workspace: "Workspace",
  none: "nenhum",
  noAgents: "Nenhum subagente nesta sessão.",
  emptySideChat: "Chat lateral vazio.",
  sideChatNote: "Nota do chat lateral",
  addProvider: "Adicionar provider",
  notChecked: "ainda não verificado",
  justNow: "agora",
  checkProviderFirst: "Conecte o provider para verificar.",
  connected: "Conectado",
  noKey: "Sem chave",
  disabled: "Desligado",
  notConnected: "Não conectado",
  status: "Status",
  statusConnected: "Conectado. A chave fica no servidor.",
  statusMissing: "Não conectado. Informe a chave e conecte.",
  displayName: "Nome de exibição",
  baseUrl: "URL base",
  protocol: "Protocolo",
  openaiCompatible: "OpenAI compatível",
  account: "Conta",
  keyHint: "A chave de API fica só no servidor e não volta para a tela.",
  savedKey: "chave salva",
  pasteKey: "cole a chave de API",
  connect: "Conectar",
  active: "Ativo",
  useInChat: "Usar no chat",
  remove: "Remover",
  customProvider: "Personalizado",
  loading: "Carregando…",
  noEnvironment: "Nenhum ambiente configurado. Conecte GitHub, Bitbucket ou outro serviço para ver {kind}.",
  thePullRequests: "os pull requests",
  theIssues: "as issues",
  configureEnvironment: "Configurar ambiente",
  noPullsFound: "Nenhum pull request encontrado.",
  noIssuesFound: "Nenhuma issue encontrada.",
  connectRepository: "Conectar repositório",
  githubHint: "Autorize no navegador",
  gitlabHint: "Autorize no navegador",
  bitbucketHint: "Autorize no navegador",
  azureHint: "Autorize e informe a organização",
  gitUrl: "URL Git",
  gitUrlHint: "Clone direto por URL",
  organization: "Organização",
  accessToken: "Token de acesso",
  connecting: "Conectando...",
  connectAndList: "Conectar e listar repos",
  authorizeAndList: "Autorizar e listar repos",
  authorizeHint: "A página do provedor abre para você autorizar o acesso.",
  waitingAuth: "Aguardando autorização no {name}…",
  openAgain: "Abrir {name} de novo",
  privateRepo: "privado",
  publicRepo: "público",
  refresh: "Atualizar",
  noFiles: "sem arquivos",
  venvMissing: "venv ainda não criado",
  createVenv: "Criar venv",
  install: "Instalar",
  notebooks: "Notebooks",
  save: "Salvar",
  trainSample: "Treinar amostra",
  runCell: "Rodar célula",
  nullsStats: "Nulos e estatística",
  column: "coluna",
  type: "tipo",
  nulls: "nulos",
  mean: "média",
  deviation: "desvio",
  correlation: "Correlação",
  distribution: "Distribuição e outliers",
  row: "linha",
  runQuery: "Executar leitura",
  refreshRuns: "Atualizar runs",
  newTraining: "Novo treino",
  history: "Histórico",
  lossAccuracy: "Loss e accuracy",
  refreshRegistry: "Atualizar registry",
  version: "versão",
  stage: "estágio",
  metrics: "métricas",
  artifact: "artefato",
  production: "Produção",
  export: "Exportar",
  compareVersions: "Comparar versões",
  changeHistory: "Histórico de alterações",
  pipelines: "Pipelines",
  run: "Rodar",
  deployInfer: "Deploy e inferência",
  registerModelFirst: "registre um modelo antes do deploy",
  publishLatest: "Publicar última versão",
  publishFirst: "publique um modelo primeiro",
  infer: "Inferir",
  compareDrift: "Comparar baseline e produção",
  sqlDatabases: "PostgreSQL e MySQL",
  dataDrift: "Data drift",
  noGit: "sem git",
  connectedStatus: "conectado",
};

const dictionaries: Record<Locale, Record<MessageKey, string>> = { en, pt };

const ERRORS: Record<string, { en: string; pt: string }> = {
  "tipo de repositório não suportado": { en: "unsupported repository type", pt: "tipo de repositório não suportado" },
  "não foi possível iniciar o cliente HTTP": { en: "could not start the HTTP client", pt: "não foi possível iniciar o cliente HTTP" },
  "falha ao conectar no serviço de repositório": { en: "failed to connect to the repository service", pt: "falha ao conectar no serviço de repositório" },
  "pasta não encontrada": { en: "folder not found", pt: "pasta não encontrada" },
  "arquivo não encontrado": { en: "file not found", pt: "arquivo não encontrado" },
  "arquivo sem pasta": { en: "file has no folder", pt: "arquivo sem pasta" },
  "informe a URL do repositório": { en: "enter the repository URL", pt: "informe a URL do repositório" },
  "informe o token da conexão": { en: "enter the connection token", pt: "informe o token da conexão" },
  "informe a organização": { en: "enter the organization", pt: "informe a organização" },
  "autorização cancelada": { en: "authorization cancelled", pt: "autorização cancelada" },
  "autorização expirou": { en: "authorization expired", pt: "autorização expirou" },
  "não foi possível abrir o navegador": { en: "could not open the browser", pt: "não foi possível abrir o navegador" },
  "não foi possível iniciar a autorização no navegador": { en: "could not start browser authorization", pt: "não foi possível iniciar a autorização no navegador" },
  "não foi possível registrar o aplicativo GitHub": { en: "could not register the GitHub app", pt: "não foi possível registrar o aplicativo GitHub" },
  "aplicativo GitHub ainda não foi criado": { en: "the GitHub app has not been created yet", pt: "aplicativo GitHub ainda não foi criado" },
  "autorize o GitHub novamente": { en: "authorize GitHub again", pt: "autorize o GitHub novamente" },
  "informe a URL do serviço": { en: "enter the service URL", pt: "informe a URL do serviço" },
  "não foi possível conectar o repositório": { en: "could not connect the repository", pt: "não foi possível conectar o repositório" },
  "versão não encontrada": { en: "version not found", pt: "versão não encontrada" },
  "versão do deploy não encontrada": { en: "deploy version not found", pt: "versão do deploy não encontrada" },
  "mensagem vazia": { en: "empty message", pt: "mensagem vazia" },
  "Conecte um provedor": { en: "Connect a provider", pt: "Conecte um provedor" },
  "Connect a provider": { en: "Connect a provider", pt: "Conecte um provedor" },
  "informe nome, URL e modelo do provider": { en: "enter the provider name, URL, and model", pt: "informe nome, URL e modelo do provider" },
  "protocolo deve ser openai ou anthropic": { en: "protocol must be openai or anthropic", pt: "protocolo deve ser openai ou anthropic" },
  "não foi possível verificar o provider": { en: "could not verify the provider", pt: "não foi possível verificar o provider" },
  "run não encontrado": { en: "run not found", pt: "run não encontrado" },
  "modelo não encontrado": { en: "model not found", pt: "modelo não encontrado" },
  "pipeline não encontrado": { en: "pipeline not found", pt: "pipeline não encontrado" },
  "deploy não encontrado": { en: "deploy not found", pt: "deploy não encontrado" },
  "conexão não encontrada": { en: "connection not found", pt: "conexão não encontrada" },
  "chat não encontrado": { en: "chat not found", pt: "chat não encontrado" },
  "provider não encontrado": { en: "provider not found", pt: "provider não encontrado" },
  "conexão de repositório não encontrada": { en: "repository connection not found", pt: "conexão de repositório não encontrada" },
  "este projeto ainda não tem repositório git": { en: "this project does not have a git repository yet", pt: "este projeto ainda não tem repositório git" },
  "mensagem de commit vazia": { en: "empty commit message", pt: "mensagem de commit vazia" },
  "não há alterações para commit": { en: "there are no changes to commit", pt: "não há alterações para commit" },
  "nome de projeto inválido": { en: "invalid project name", pt: "nome de projeto inválido" },
  "já existe um projeto com esse nome": { en: "a project with that name already exists", pt: "já existe um projeto com esse nome" },
  "pasta do projeto não existe": { en: "project folder does not exist", pt: "pasta do projeto não existe" },
  "formato não suportado": { en: "unsupported format", pt: "formato não suportado" },
  "coluna não encontrada": { en: "column not found", pt: "coluna não encontrada" },
  "JSON precisa ser uma lista de objetos": { en: "JSON must be a list of objects", pt: "JSON precisa ser uma lista de objetos" },
  "caminho não encontrado": { en: "path not found", pt: "caminho não encontrado" },
  "arquivo grande demais para o editor": { en: "file is too large for the editor", pt: "arquivo grande demais para o editor" },
  "já existe": { en: "already exists", pt: "já existe" },
  "célula inexistente": { en: "cell does not exist", pt: "célula inexistente" },
  "caminho absoluto não é permitido": { en: "absolute paths are not allowed", pt: "caminho absoluto não é permitido" },
  "caminho fora do workspace": { en: "path is outside the workspace", pt: "caminho fora do workspace" },
  "caminho inválido": { en: "invalid path", pt: "caminho inválido" },
  "passo sem command": { en: "step has no command", pt: "passo sem command" },
  "passo profile sem dataset": { en: "profile step has no dataset", pt: "passo profile sem dataset" },
  "consulta vazia": { en: "empty query", pt: "consulta vazia" },
  "envie uma consulta por vez": { en: "send one query at a time", pt: "envie uma consulta por vez" },
  "use postgres ou mysql": { en: "use postgres or mysql", pt: "use postgres ou mysql" },
  "informe ao menos um pacote": { en: "enter at least one package", pt: "informe ao menos um pacote" },
  "conectado": { en: "connected", pt: "conectado" },
  "connected": { en: "connected", pt: "conectado" },
  "credencial recusada": { en: "credential rejected", pt: "credencial recusada" },
  "exportação inicial": { en: "initial export", pt: "exportação inicial" },
  "initial export": { en: "initial export", pt: "exportação inicial" },
};

const PREFIXES: { prefix: string; en: string; pt: string }[] = [
  { prefix: "não foi possível abrir o seletor: ", en: "could not open the picker: ", pt: "não foi possível abrir o seletor: " },
  { prefix: "git indisponível: ", en: "git unavailable: ", pt: "git indisponível: " },
  { prefix: "pacote inválido: ", en: "invalid package: ", pt: "pacote inválido: " },
  { prefix: "passo desconhecido: ", en: "unknown step: ", pt: "passo desconhecido: " },
  { prefix: "feature ausente: ", en: "missing feature: ", pt: "feature ausente: " },
  { prefix: "terminal indisponível: ", en: "terminal unavailable: ", pt: "terminal indisponível: " },
];

export function readLocale(): Locale {
  try {
    const saved = localStorage.getItem("stillk.language");
    if (saved === "pt" || saved === "en") return saved;
  } catch {
    /* ignore */
  }
  return "en";
}

export function translate(locale: Locale, key: MessageKey, vars?: Record<string, string | number>) {
  let text = dictionaries[locale][key] || en[key] || key;
  if (vars) {
    for (const [name, value] of Object.entries(vars)) text = text.replaceAll(`{${name}}`, String(value));
  }
  return text;
}

export function translateError(message: string, locale: Locale) {
  const exact = ERRORS[message];
  if (exact) return exact[locale];
  for (const item of PREFIXES) {
    if (message.startsWith(item.prefix)) return `${item[locale]}${message.slice(item.prefix.length)}`;
  }
  const missing = message.match(/^(.+) não respondeu$/);
  if (missing) return locale === "en" ? `${missing[1]} did not respond` : message;
  const refused = message.match(/^(.+) recusou a verificação \((\d+)\)$/);
  if (refused) return locale === "en" ? `${refused[1]} refused verification (${refused[2]})` : message;
  const call = message.match(/^falha ao chamar (.+)$/);
  if (call) return locale === "en" ? `failed to call ${call[1]}` : message;
  const invalid = message.match(/^(.+) respondeu de forma inválida$/);
  if (invalid) return locale === "en" ? `${invalid[1]} returned an invalid response` : message;
  const empty = message.match(/^(.+) não devolveu texto$/);
  if (empty) return locale === "en" ? `${empty[1]} returned no text` : message;
  const registered = message.match(/^versão (\d+) registrada$/);
  if (registered) return locale === "en" ? `version ${registered[1]} registered` : message;
  const registeredEn = message.match(/^version (\d+) registered$/);
  if (registeredEn) return locale === "pt" ? `versão ${registeredEn[1]} registrada` : message;
  const moved = message.match(/^versão (\d+) movida para (.+)$/);
  if (moved) return locale === "en" ? `version ${moved[1]} moved to ${moved[2]}` : message;
  const movedEn = message.match(/^version (\d+) moved to (.+)$/);
  if (movedEn) return locale === "pt" ? `versão ${movedEn[1]} movida para ${movedEn[2]}` : message;
  return message;
}

export function isDefaultChatTitle(title: string) {
  return title === "New chat" || title === "Novo chat";
}

export function isConnectProvider(value: string) {
  return value === "Connect a provider" || value === "Conecte um provedor" || value === "Stillk Copilot";
}

const I18nContext = createContext<{
  locale: Locale;
  setLocale: (locale: Locale) => void;
  t: (key: MessageKey, vars?: Record<string, string | number>) => string;
} | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(readLocale);

  useEffect(() => {
    document.documentElement.lang = locale === "pt" ? "pt-BR" : "en";
  }, [locale]);

  const value = useMemo(() => ({
    locale,
    setLocale(next: Locale) {
      localStorage.setItem("stillk.language", next);
      setLocaleState(next);
    },
    t(key: MessageKey, vars?: Record<string, string | number>) {
      return translate(locale, key, vars);
    },
  }), [locale]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  const value = useContext(I18nContext);
  if (!value) throw new Error("I18nProvider missing");
  return value;
}
