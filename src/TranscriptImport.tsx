import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { parseTranscript, type ParsedTranscript } from "./parseTranscript";

function baseName(path: string) {
  return path.split(/[\\/]/).pop() ?? path;
}

export default function TranscriptImport({
  docKey,
  current,
  pageCount,
  onDone,
}: {
  docKey: string | null;
  current: number; // 0-based
  pageCount: number;
  onDone: () => void;
}) {
  const [pending, setPending] = useState<{ name: string; parsed: ParsedTranscript } | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  async function choose() {
    setMessage(null);
    if (docKey === null) {
      setMessage("Still identifying this file. Try again in a moment.");
      return;
    }
    const picked = await open({
      multiple: false,
      filters: [{ name: "Transcript", extensions: ["txt", "srt"] }],
    });
    if (typeof picked !== "string") return;
    try {
      const text = await invoke<string>("read_text_file", { path: picked });
      const parsed = parseTranscript(text, current + 1, pageCount);
      if (parsed.entries.length === 0) {
        setMessage("No entries found in that file.");
        return;
      }
      setPending({ name: baseName(picked), parsed });
    } catch (e) {
      setMessage(String(e));
    }
  }

  async function confirm() {
    if (!pending || docKey === null) return;
    try {
      const n = await invoke<number>("subtext_add_many", {
        docKey,
        items: pending.parsed.entries,
      });
      setPending(null);
      setMessage(`Imported ${n} entries.`);
      onDone();
    } catch (e) {
      setMessage(String(e));
    }
  }

  let summary = "";
  if (pending) {
    const pages = pending.parsed.entries.map((e) => e.page);
    const lo = Math.min(...pages);
    const hi = Math.max(...pages);
    summary =
      `${pending.name}: ${pending.parsed.entries.length} entries, ` +
      (lo === hi ? `page ${lo}` : `pages ${lo}–${hi}`) +
      (pending.parsed.ignored ? ` (${pending.parsed.ignored} ignored)` : "");
  }

  return (
    <div style={{ padding: "0 8px 8px" }}>
      <button onClick={choose}>Import transcript…</button>
      {message && (
        <div style={{ marginTop: 6, color: "var(--text-dim)", overflowWrap: "anywhere" }}>
          {message}
        </div>
      )}
      {pending && (
        <div
          style={{
            marginTop: 6,
            padding: 8,
            background: "var(--bg-control)",
            borderRadius: 4,
            overflowWrap: "anywhere",
          }}
        >
          <div>{summary}</div>
          <div style={{ display: "flex", gap: 6, marginTop: 6 }}>
            <button onClick={confirm}>Import</button>
            <button onClick={() => setPending(null)}>Cancel</button>
          </div>
        </div>
      )}
    </div>
  );
}