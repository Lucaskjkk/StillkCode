export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    headers: { "Content-Type": "application/json", ...(init?.headers ?? {}) },
    ...init,
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw new Error(data.error || `falha em ${path}`);
  }
  return data as T;
}

export type FileNode = {
  name: string;
  path: string;
  kind: string;
  language?: string | null;
  children: FileNode[];
};

export type Table = {
  name: string;
  source: string;
  columns: string[];
  rows: (string | null)[][];
  truncated: boolean;
};
