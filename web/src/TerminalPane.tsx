import { useEffect, useRef } from "react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";

export default function TerminalPane({ embedded = false }: { embedded?: boolean }) {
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
    const sendSize = () => {
      fit.fit();
      if (socket.readyState === WebSocket.OPEN) {
        socket.send(JSON.stringify({ type: "resize", cols: term.cols, rows: term.rows }));
      }
    };
    socket.onopen = () => sendSize();
    socket.onmessage = (event) => term.write(String(event.data));
    term.onData((data) => { if (socket.readyState === WebSocket.OPEN) socket.send(data); });
    const observer = new ResizeObserver(() => sendSize());
    observer.observe(host.current);
    window.addEventListener("resize", sendSize);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", sendSize);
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
