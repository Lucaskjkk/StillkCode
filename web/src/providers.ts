export type ProviderItem = {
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

export function providerReady(item: ProviderItem) {
  if (!item.enabled) return false;
  if (item.has_key || item.kind === "ollama") return true;
  const url = item.base_url.toLowerCase();
  return url.includes("127.0.0.1") || url.includes("localhost");
}
