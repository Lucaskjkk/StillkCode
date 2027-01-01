import { lazy, Suspense, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, type Table } from "./api";
import { translateError, useI18n } from "./i18n";

const DatasetChart = lazy(() => import("./DatasetChart"));
const ExperimentChart = lazy(() => import("./ExperimentChart"));

function formatMetrics(metrics: unknown) {
  if (!metrics || typeof metrics !== "object" || Array.isArray(metrics)) return "";
  return Object.entries(metrics as Record<string, unknown>)
    .map(([key, value]) => `${key} ${typeof value === "number" ? value.toFixed(3) : String(value)}`)
    .join(" · ");
}

function formatStamp(value: unknown) {
  if (typeof value !== "string" || !value) return "";
  return value.replace("T", " ").slice(0, 16);
}

function historyAction(action: string, t: (key: "historyCreate" | "historyRegister" | "historyStage" | "historyDeploy") => string) {
  if (action === "create") return t("historyCreate");
  if (action === "register") return t("historyRegister");
  if (action === "stage") return t("historyStage");
  if (action === "deploy") return t("historyDeploy");
  return action;
}

function formatCompareMetrics(metrics: unknown) {
  if (!metrics || typeof metrics !== "object" || Array.isArray(metrics)) return "{\n}";
  const entries = Object.entries(metrics as Record<string, unknown>);
  if (entries.length === 0) return "{\n}";
  const lines = entries.map(([key, value]) => {
    const rendered = typeof value === "number" ? value.toFixed(3) : JSON.stringify(value);
    return `  ${JSON.stringify(key)}: ${rendered}`;
  });
  return `{\n${lines.join(",\n")}\n}`;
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

export function DatasetView({ onError }: { onError: (value: string) => void }) {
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
  const [sqlTable, setSqlTable] = useState<Table | null>(null);
  const [loaded, setLoaded] = useState(false);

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
    }).catch((err: Error) => onError(err.message)).finally(() => setLoaded(true));
  }, []);

  const hist = useMemo(() => (dist?.bins || []).map((bin: any) => ({ name: bin.start.toFixed(1), count: bin.count })), [dist]);

  return (
    <section className="page">
      <div className="toolbar">
        {datasets.map((path) => (
          <button key={path} className={`chip ${selected === path ? "on" : ""}`} onClick={() => load(path)}>{path}</button>
        ))}
      </div>
      {loaded && datasets.length === 0 ? <p className="muted">{t("noDatasets")}</p> : null}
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
            try {
              setDist(await api(`/api/datasets/distribution?path=${encodeURIComponent(selected)}&column=${encodeURIComponent(next)}`));
            } catch (err) {
              onError((err as Error).message);
            }
          }}>
            {table?.columns.map((name) => <option key={name}>{name}</option>)}
          </select>
          <div className="chart">
            <Suspense fallback={<div className="chart" />}>
              <DatasetChart data={hist} />
            </Suspense>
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
          try { setSqlTable(await api<Table>("/api/sql/query", { method: "POST", body: JSON.stringify({ engine, url, query }) })); }
          catch (err) { onError((err as Error).message); }
        }}>{t("runQuery")}</button>
        {sqlTable ? (
          <>
            <h3 className="sql-result-title">{t("queryResult")}</h3>
            <DataTable table={sqlTable} />
          </>
        ) : null}
      </article>
    </section>
  );
}

export function ExperimentView({ onError }: { onError: (value: string) => void }) {
  const { t } = useI18n();
  const [runs, setRuns] = useState<any[]>([]);
  const [loaded, setLoaded] = useState(false);
  async function refresh() {
    try {
      setRuns(await api("/api/runs"));
    } catch (err) {
      onError((err as Error).message);
    } finally {
      setLoaded(true);
    }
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
          {loaded && runs.length === 0 ? <p className="muted">{t("noRuns")}</p> : null}
          {runs.map((run) => {
            const accuracy = [...(run.metrics || [])].reverse().find((metric: { key: string }) => metric.key === "accuracy");
            return (
              <div key={run.id} className="runline">
                <div>
                  <strong>{run.name}</strong>
                  <div className="muted run-meta">{run.status}{run.started_at ? ` · ${String(run.started_at).replace("T", " ").slice(0, 16)}` : ""}</div>
                  {run.notes ? <div className="muted run-notes" title={run.notes}>{run.notes}</div> : null}
                </div>
                {accuracy ? <span className="run-metric">{Number(accuracy.value).toFixed(3)}</span> : null}
              </div>
            );
          })}
        </article>
        <article className="card chart-card">
          <h2>{t("lossAccuracy")}</h2>
          {loaded && keys.length === 0 ? <p className="muted">{t("noChart")}</p> : null}
          {keys.length > 0 ? (
            <div className="chart tall">
              <Suspense fallback={<div className="chart tall" />}>
                <ExperimentChart data={chart} keys={keys} />
              </Suspense>
            </div>
          ) : null}
        </article>
      </div>
    </section>
  );
}

export function RegistryView({ onError }: { onError: (value: string) => void }) {
  const { t, locale } = useI18n();
  const [models, setModels] = useState<any[]>([]);
  const [history, setHistory] = useState<any[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [leftVersion, setLeftVersion] = useState<number | null>(null);
  const [rightVersion, setRightVersion] = useState<number | null>(null);
  const [selectedId, setSelectedId] = useState("");
  const selectedIdRef = useRef(selectedId);
  selectedIdRef.current = selectedId;
  async function refresh(preferredId?: string) {
    try {
      const list = await api<any[]>("/api/models");
      setModels(list);
      const wanted = preferredId ?? selectedIdRef.current;
      const current = list.find((item) => item.id === wanted)
        ?? list.find((item) => (item.versions ?? []).length > 0)
        ?? list[0];
      const switched = !!preferredId && preferredId !== selectedIdRef.current;
      setSelectedId(current?.id ?? "");
      const versions = current?.versions ?? [];
      const numbers = versions.map((item: { version: number }) => item.version);
      setLeftVersion((value) => (!switched && value != null && numbers.includes(value) ? value : (numbers[0] ?? null)));
      setRightVersion((value) => (!switched && value != null && numbers.includes(value) ? value : (numbers[1] ?? numbers[0] ?? null)));
      if (current) setHistory(await api(`/api/models/${current.id}/history`));
      else setHistory([]);
    } catch (err) {
      onError((err as Error).message);
    } finally {
      setLoaded(true);
    }
  }
  useEffect(() => { refresh(); }, []);
  const model = models.find((item) => item.id === selectedId) ?? models[0];
  const versions = model?.versions ?? [];
  const left = versions.find((item: { version: number }) => item.version === leftVersion) ?? versions[0];
  const right = versions.find((item: { version: number }) => item.version === rightVersion) ?? versions[1] ?? versions[0];
  async function moveStage(modelId: string, version: number, stage: string) {
    try {
      await api(`/api/models/${modelId}/versions/${version}/stage`, { method: "POST", body: JSON.stringify({ stage }) });
      await refresh();
    } catch (err) {
      onError((err as Error).message);
    }
  }
  async function exportVersion(item: { id: string; name: string }, version: number) {
    try {
      await api(`/api/models/${item.id}/versions/${version}/export`, { method: "POST", body: JSON.stringify({ dest: `artifacts/${item.name}-v${version}.json` }) });
    } catch (err) {
      onError((err as Error).message);
    }
  }
  return (
    <section className="page">
      <div className="toolbar">
        <button className="ghost" onClick={() => refresh()}>{t("refreshRegistry")}</button>
      </div>
      {loaded && models.length === 0 ? <p className="muted">{t("noModels")}</p> : null}
      {models.map((item) => (
        <article className="card" key={item.id}>
          <h2>{item.name} · {item.task}</h2>
          {item.versions.length === 0 ? <p className="muted">{t("noVersions")}</p> : (
          <TableScroll>
          <table className="model-table">
            <thead><tr><th>{t("version")}</th><th>{t("stage")}</th><th>{t("metrics")}</th><th>{t("notes")}</th><th>{t("artifact")}</th><th className="model-actions"></th></tr></thead>
            <tbody>
              {item.versions.map((version: any) => (
                <tr key={version.id}>
                  <td data-label={t("version")}>v{version.version}</td>
                  <td data-label={t("stage")}>{version.stage}</td>
                  <td className="metrics-cell" data-label={t("metrics")}>
                    {formatMetrics(version.metrics)}
                  </td>
                  <td className="notes-cell" data-label={t("notes")} title={version.notes || undefined}>{version.notes || "—"}</td>
                  <td className="artifact-cell" data-label={t("artifact")} title={version.artifact_path}>{version.artifact_path}</td>
                  <td className="model-actions">
                    {(["staging", "production", "archived"] as const).map((stage) => (
                      <button
                        key={stage}
                        className="ghost"
                        disabled={version.stage === stage}
                        aria-pressed={version.stage === stage}
                        onClick={() => moveStage(item.id, version.version, stage)}
                      >
                        {t(stage)}
                      </button>
                    ))}
                    <button className="ghost" onClick={() => exportVersion(item, version.version)}>{t("export")}</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          </TableScroll>
          )}
        </article>
      ))}
      <article className="card">
        <h2>{t("compareVersions")}</h2>
        {models.length > 1 ? (
          <div className="toolbar">
            {models.map((item) => (
              <button key={item.id} className={`chip ${item.id === model?.id ? "on" : ""}`} onClick={() => refresh(item.id)}>{item.name}</button>
            ))}
          </div>
        ) : null}
        {loaded && versions.length === 0 ? <p className="muted">{t("noCompareVersions")}</p> : versions.length === 0 ? null : (
          <>
            <div className="compare-picks">
              <label>
                {t("compareLeft")}
                <select value={left?.version ?? ""} onChange={(event) => setLeftVersion(Number(event.target.value))}>
                  {versions.map((version: { id: string; version: number }) => (
                    <option key={version.id} value={version.version}>v{version.version}</option>
                  ))}
                </select>
              </label>
              <label>
                {t("compareRight")}
                <select value={right?.version ?? ""} onChange={(event) => setRightVersion(Number(event.target.value))}>
                  {versions.map((version: { id: string; version: number }) => (
                    <option key={version.id} value={version.version}>v{version.version}</option>
                  ))}
                </select>
              </label>
            </div>
            <div className="grid2">
              {[left, right].map((version, index) => (
                <div key={`${version?.id ?? "none"}-${index}`} className="compare-block">
                  <div className="muted">v{version?.version ?? "—"} · {version?.stage ?? ""}</div>
                  {version?.notes ? <div className="muted version-notes" title={version.notes}>{version.notes}</div> : null}
                  <pre>{formatCompareMetrics(version?.metrics ?? {})}</pre>
                </div>
              ))}
            </div>
          </>
        )}
      </article>
      <article className="card">
        <h2>{t("changeHistory")}</h2>
        {loaded && history.length === 0 ? <p className="muted">{t("noHistory")}</p> : history.length === 0 ? null : (
          <ul className="plain history-list">{history.map((event) => (
            <li key={event.id} className="history-event">
              <span title={`${historyAction(event.action, t)} · ${translateError(event.detail, locale)}`}>{historyAction(event.action, t)} · {translateError(event.detail, locale)}</span>
              {event.created_at ? <span className="muted">{formatStamp(event.created_at)}</span> : null}
            </li>
          ))}</ul>
        )}
      </article>
    </section>
  );
}

export function PipelineView({ onError }: { onError: (value: string) => void }) {
  const { t } = useI18n();
  const [pipelines, setPipelines] = useState<any[]>([]);
  const [deployments, setDeployments] = useState<any[]>([]);
  const [models, setModels] = useState<any[]>([]);
  const [log, setLog] = useState("");
  const [inferOut, setInferOut] = useState("");
  const [drift, setDrift] = useState<any>(null);
  const [features, setFeatures] = useState('{"sepal_length":5.1,"sepal_width":3.5,"petal_length":1.4,"petal_width":0.2}');
  const [loaded, setLoaded] = useState(false);

  async function refresh() {
    try {
      const [p, d, m] = await Promise.all([api<any[]>("/api/pipelines"), api<any[]>("/api/deployments"), api<any[]>("/api/models")]);
      setPipelines(p); setDeployments(d); setModels(m);
    } catch (err) { onError((err as Error).message); }
    finally { setLoaded(true); }
  }
  useEffect(() => { refresh(); }, []);

  return (
    <section className="page">
      <div className="grid2">
        <article className="card">
          <h2>{t("pipelines")}</h2>
          {loaded && pipelines.length === 0 ? <p className="muted">{t("noPipelines")}</p> : null}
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
            try {
              await api("/api/deployments", { method: "POST", body: JSON.stringify({ model_id: model.id, version: version.version, name: `${model.name}-api` }) });
              await refresh();
            } catch (err) {
              onError((err as Error).message);
            }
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
