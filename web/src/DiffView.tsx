import { ChevronDown, ChevronRight, SquarePen } from "lucide-react";
import { useI18n } from "./i18n";

export type GitChange = { path: string; status: string; additions: number; deletions: number; patch: string };

function fileBase(path: string) {
  const parts = path.split(/[/\\]/);
  return parts[parts.length - 1] || path;
}

export default function DiffView({
  changes,
  gitFiles,
  expanded,
  onToggle,
  onOpenFile,
}: {
  changes: GitChange[];
  gitFiles: { path: string; status: string }[];
  expanded: Record<string, boolean>;
  onToggle: (path: string) => void;
  onOpenFile: (path: string) => void;
}) {
  const { t } = useI18n();
  const rows = changes.length ? changes : gitFiles.map((file) => ({ ...file, additions: 0, deletions: 0, patch: "" }));
  return (
    <div className="right-stack">
      <div className="diff-summary">
        <span>{t("filesChanged", { count: String(changes.length || gitFiles.length) })}</span>
        <span className="plus">+{changes.reduce((sum, item) => sum + item.additions, 0)}</span>
        <span className="minus">-{changes.reduce((sum, item) => sum + item.deletions, 0)}</span>
      </div>
      {rows.map((file) => {
        const open = !!expanded[file.path];
        return (
          <div key={file.path} className="diff-file">
            <div className="diff-file-head">
              <button className="diff-toggle" onClick={() => onToggle(file.path)}>
                {open ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                <span className="diff-status">{file.status}</span>
                <span className="diff-path" title={file.path}>
                  <span className="diff-path-full">{file.path}</span>
                  <span className="diff-path-base">{fileBase(file.path)}</span>
                </span>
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
  );
}
