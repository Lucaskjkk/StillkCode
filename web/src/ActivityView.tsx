import { useEffect, useState } from "react";
import { api } from "./api";
import { translateError, useI18n } from "./i18n";
import { RepoLogo } from "./logos";

function formatStamp(value: string) {
  return value.replace("T", " ").slice(0, 16);
}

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

export default function ActivityView({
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
              <small>{item.repo || item.host} · #{item.number} · {item.state}{item.author ? ` · ${item.author}` : ""}{item.updated_at ? ` · ${formatStamp(item.updated_at)}` : ""}</small>
            </span>
          </a>
        ))}
      </div>
    </div>
  );
}
