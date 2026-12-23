import type { ReactNode } from "react";

function Mark({ children, bg }: { children: ReactNode; bg: string }) {
  return (
    <span className="logo-mark" style={{ background: bg }}>
      {children}
    </span>
  );
}

export function ProviderLogo({ kind }: { kind: string }) {
  switch (kind) {
    case "openai":
      return (
        <Mark bg="#0f0f0f">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fff" d="M12 3.2 14.4 7l4.4.4-3.2 3 1 4.3L12 12.8 7.4 14.7l1-4.3-3.2-3L9.6 7 12 3.2Zm0 6.2a2.6 2.6 0 1 0 0 5.2 2.6 2.6 0 0 0 0-5.2Z"/></svg>
        </Mark>
      );
    case "anthropic":
      return (
        <Mark bg="#d97757">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fff" d="M12 3.2 13.3 8l4.7-2.4-2.4 4.7 4.8 1.3-4.8 1.3 2.4 4.7L13.3 16 12 20.8 10.7 16 6 17.6l2.4-4.7L3.6 11.6l4.8-1.3L6 5.6 10.7 8 12 3.2Z"/></svg>
        </Mark>
      );
    case "gemini":
      return (
        <Mark bg="#1a73e8">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fff" d="M12 2.4c.4 4.2 2.8 6.6 7 7-4.2.4-6.6 2.8-7 7-.4-4.2-2.8-6.6-7-7 4.2-.4 6.6-2.8 7-7Z"/></svg>
        </Mark>
      );
    case "grok":
      return (
        <Mark bg="#111">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fff" d="M5 18.5 14.8 5H19L9.2 18.5H5Zm8.2 0L18.8 11h-3.1l-2.5 3.4V11H10v7.5h3.2Z"/></svg>
        </Mark>
      );
    case "opencode":
      return (
        <Mark bg="#1c1c1c">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#f4f4f5" d="M7 6h7.5A3.5 3.5 0 0 1 18 9.5v5A3.5 3.5 0 0 1 14.5 18H7V6Zm2 2v8h5.2a1.5 1.5 0 0 0 1.5-1.5v-5A1.5 1.5 0 0 0 14.2 8H9Z"/></svg>
        </Mark>
      );
    case "openrouter":
      return (
        <Mark bg="#111827">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#a78bfa" d="M4 12h4l2-4 4 8 2-4h4v2h-2.8l-2.2 4.4L11 10.8 9.2 14H4v-2Z"/></svg>
        </Mark>
      );
    case "groq":
      return (
        <Mark bg="#f55036">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fff" d="M12 4a8 8 0 1 1-5.3 14l1.6-1.5A5.8 5.8 0 1 0 12 6.2V4Zm-1 4h2v5.2l3 1.8-1 1.7-4-2.4V8Z"/></svg>
        </Mark>
      );
    case "ollama":
      return (
        <Mark bg="#fff">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#111" d="M8 8.5c0-2 1.3-3.5 4-3.5s4 1.5 4 3.5V11h1.5v5.5A3.5 3.5 0 0 1 14 20h-4a3.5 3.5 0 0 1-3.5-3.5V11H8V8.5Zm2 0V11h4V8.5c0-.8-.6-1.5-2-1.5s-2 .7-2 1.5Zm0 5.2a1 1 0 1 0 0 2 1 1 0 0 0 0-2Zm4 0a1 1 0 1 0 0 2 1 1 0 0 0 0-2Z"/></svg>
        </Mark>
      );
    default:
      return (
        <Mark bg="#27272a">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#e4e4e7" d="M12 5v14M5 12h14" stroke="#e4e4e7" strokeWidth="2"/></svg>
        </Mark>
      );
  }
}

export function RepoLogo({ kind }: { kind: string }) {
  switch (kind) {
    case "github":
      return (
        <Mark bg="#f4f4f5">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#111" d="M12 3.5a8.5 8.5 0 0 0-2.7 16.6c.4.1.6-.2.6-.4v-1.5c-2.4.5-2.9-1-2.9-1-.4-1-.9-1.3-.9-1.3-.8-.5.1-.5.1-.5.8.1 1.3.9 1.3.9.8 1.3 2 1 2.5.7.1-.6.3-1 .6-1.2-1.9-.2-3.9-1-3.9-4.2 0-.9.3-1.7.9-2.3-.1-.2-.4-1.1.1-2.3 0 0 .7-.2 2.4.9a8.2 8.2 0 0 1 4.4 0c1.7-1.1 2.4-.9 2.4-.9.5 1.2.2 2.1.1 2.3.6.6.9 1.4.9 2.3 0 3.3-2 4-3.9 4.2.3.3.6.8.6 1.6v2.3c0 .2.2.5.6.4A8.5 8.5 0 0 0 12 3.5Z"/></svg>
        </Mark>
      );
    case "gitlab":
      return (
        <Mark bg="#fff">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fc6d26" d="m12 19.2 3.1-9.4H8.9L12 19.2Z"/><path fill="#e24329" d="M12 19.2 8.9 9.8H4.6L12 19.2Z"/><path fill="#fca326" d="M4.6 9.8 3.4 13.4c-.1.4 0 .8.4 1L12 19.2 4.6 9.8Z"/><path fill="#e24329" d="M4.6 9.8h4.3L7.2 4.8c-.2-.5-.8-.5-1 0L4.6 9.8Z"/><path fill="#fc6d26" d="m12 19.2 3.1-9.4h4.3L12 19.2Z"/><path fill="#fca326" d="m19.4 9.8 1.2 3.6c.1.4 0 .8-.4 1L12 19.2l7.4-9.4Z"/><path fill="#e24329" d="M19.4 9.8h-4.3l1.7-5c.2-.5.8-.5 1 0l1.6 5Z"/></svg>
        </Mark>
      );
    case "bitbucket":
      return (
        <Mark bg="#0052cc">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fff" d="M4.2 5.5h15.6l-1.5 13H5.8l-1.6-13Zm4.2 3.2.8 6.1h5.6l.8-6.1H8.4Z"/></svg>
        </Mark>
      );
    case "azure":
      return (
        <Mark bg="#0078d4">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="#fff" d="M8.2 18.5 13.8 5h3.4l-6.8 13.5H8.2Zm-3.4 0L9.2 8.8l1.7 3.4-2.4 6.3H4.8Zm9.1 0 1.6-3.2 2.7 3.2h-4.3Z"/></svg>
        </Mark>
      );
    default:
      return (
        <Mark bg="#27272a">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="none" stroke="#e4e4e7" strokeWidth="1.8" d="M7 8.5h10v8H7zM9.5 8.5V7a2.5 2.5 0 0 1 5 0v1.5"/></svg>
        </Mark>
      );
  }
}
