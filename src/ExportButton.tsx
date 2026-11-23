import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { FileDown } from "lucide-react";
import IconButton from "./IconButton";

export default function ExportButton({
  docId,
  docKey,
  path,
}: {
  docId: number;
  docKey: string;
  path: string;
}) {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  async function run() {
    const base = path.split(/[\\/]/).pop() ?? "document.pdf";
    const suggested = base.replace(/\.pdf$/i, "") + " (highlighted).pdf";
    const out = await save({
      defaultPath: suggested,
      filters: [{ name: "PDF", extensions: ["pdf"] }],
    });
    if (!out) return;
    setBusy(true);
    setMessage(null);
    try {
      const n = await invoke<number>("export_with_highlights", {
        id: docId,
        docKey,
        outPath: out,
      });
      setMessage(`Saved a copy with ${n} highlight rectangles.`);
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
      window.setTimeout(() => setMessage(null), 6000);
    }
  }

  return (
    <>
      <IconButton label="Save a copy with highlights" disabled={busy} onClick={run}>
        <FileDown size={16} strokeWidth={1.75} />
      </IconButton>
      {busy && <span style={{ color: "var(--text-dim)" }}>Saving…</span>}
      {message && <span style={{ color: "var(--text-dim)" }}>{message}</span>}
    </>
  );
}