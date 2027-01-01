import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import {
  ChevronDown,
  ChevronRight,
  File,
  FileCode2,
  FileJson,
  FileSpreadsheet,
  FileText,
  Folder,
  FolderOpen,
  Package,
} from "lucide-react";
import { type FileNode } from "./api";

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

export function PanelFileTree({ node, openPath, onOpen }: { node: FileNode; openPath: string; onOpen: (path: string) => void }) {
  return <TreeView node={node} openPath={openPath} onOpen={onOpen} />;
}

export function FileTree({ node, openPath, onOpen }: { node: FileNode; openPath: string; onOpen: (path: string) => void }) {
  return <TreeView node={node} openPath={openPath} onOpen={onOpen} />;
}
