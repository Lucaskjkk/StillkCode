import { useEffect, useState } from "react";
import { Plus } from "lucide-react";
import { api } from "./api";
import { translateError, useI18n } from "./i18n";
import { ProviderLogo } from "./logos";
import { providerReady, type ProviderItem } from "./providers";

export default function SettingsView({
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
