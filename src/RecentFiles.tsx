import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen } from "lucide-react";

function baseName(path: string) {
  return path.split(/[\\/]/).pop() ?? path;
}

function folderOf(path: string) {
  const i = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return i > 0 ? path.slice(0, i) : "";
}

export default function RecentFiles({
  onOpen,
  onPick,
}: {
  onOpen: (path: string) => void;
  onPick: () => void;
}) {
  const [items, setItems] = useState<string[] | null>(null);

  function load() {
    invoke<string[]>("recent_list")
      .then(setItems)
      .catch(() => setItems([]));
  }

  useEffect(load, []);

  async function remove(path: string) {
    await invoke("recent_remove", { path }).catch(() => {});
    load();
  }

  async function clear() {
    await invoke("recent_clear").catch(() => {});
    load();
  }

  return (
    <div style={{ margin: "40px auto", width: "min(640px, 90%)" }}>
      <div style={{ display: "flex", alignItems: "center", gap: 12, marginBottom: 16 }}>
        <span style={{ fontSize: 18, fontWeight: 600 }}>Recent files</span>
        <button onClick={onPick} style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
          <FolderOpen size={16} strokeWidth={1.75} />
          Open PDF…
        </button>
        {items && items.length > 0 && (
          <button onClick={clear} style={{ marginLeft: "auto" }}>
            Clear list
          </button>
        )}
      </div>
      {items === null && <div style={{ color: "var(--text-dim)" }}>Loading…</div>}
      {items && items.length === 0 && (
        <div style={{ color: "var(--text-dim)" }}>
          Nothing opened yet. Open a PDF to start.
        </div>
      )}
      {items?.map((path) => (
        <div key={path} className="recent-row" onClick={() => onOpen(path)} title={path}>
          <div style={{ minWidth: 0 }}>
            <div style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {baseName(path)}
            </div>
            <div
              style={{
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
                color: "var(--text-dim)",
                fontSize: "var(--fs-sm)",
              }}
            >
              {folderOf(path)}
            </div>
          </div>
          <span
            title="Remove from list"
            onClick={(e) => {
              e.stopPropagation();
              remove(path);
            }}
            style={{ cursor: "pointer", padding: "0 6px", color: "var(--text-dim)" }}
          >
            ×
          </span>
        </div>
      ))}
    </div>
  );
}