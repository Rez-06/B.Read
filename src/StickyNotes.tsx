import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { StickyNote } from "lucide-react";

export type Pin = { id: number; page: number; x: number; y: number; body: string };

export type EditorState = {
  id: number | null; // null = a new note
  page: number;
  x: number; // PDF points from the page's top-left
  y: number;
  body: string;
  anchor: { left: number; top: number }; // viewport position the popover opens near
};

export function usePins(docKey: string | null) {
  const [pins, setPins] = useState<Pin[]>([]);

  const reload = useCallback(async () => {
    if (docKey === null) {
      setPins([]);
      return;
    }
    try {
      setPins(await invoke<Pin[]>("pin_list", { docKey }));
    } catch {
      // database unavailable; keep what we have
    }
  }, [docKey]);

  useEffect(() => {
    reload();
  }, [reload]);

  const byPage = useMemo(() => {
    const map = new Map<number, Pin[]>();
    for (const p of pins) {
      const list = map.get(p.page);
      if (list) list.push(p);
      else map.set(p.page, [p]);
    }
    return map;
  }, [pins]);

    return { byPage, reload, all: pins };
}

const MARKER = 22; // px, constant at every zoom level

export function PinLayer({
  pins,
  scale,
  onOpen,
}: {
  pins: Pin[];
  scale: number; // CSS px per PDF point
  onOpen: (pin: Pin, anchor: DOMRect) => void;
}) {
  return (
    <>
      {pins.map((p) => (
        <div
          key={p.id}
          title={p.body.length > 80 ? p.body.slice(0, 80) + "…" : p.body}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            onOpen(p, e.currentTarget.getBoundingClientRect());
          }}
          style={{
            position: "absolute",
            left: p.x * scale - MARKER / 2,
            top: p.y * scale - MARKER / 2,
            width: MARKER,
            height: MARKER,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            background: "#ffd500",
            color: "#000",
            border: "1px solid rgba(0, 0, 0, 0.45)",
            borderRadius: 4,
            boxShadow: "0 1px 3px rgba(0, 0, 0, 0.45)",
            cursor: "pointer",
            zIndex: 5,
          }}
        >
          <StickyNote size={14} strokeWidth={1.75} />
        </div>
      ))}
    </>
  );
}

const WIDTH = 300;
const HEIGHT = 190;

export function NoteEditor({
  state,
  docKey,
  onClose,
}: {
  state: EditorState;
  docKey: string;
  onClose: (changed: boolean) => void;
}) {
  const [text, setText] = useState(state.body);
  const [error, setError] = useState<string | null>(null);

  const left = Math.max(8, Math.min(state.anchor.left + 14, window.innerWidth - WIDTH - 8));
  const top = Math.max(8, Math.min(state.anchor.top + 14, window.innerHeight - HEIGHT - 8));

  async function save() {
    if (!text.trim()) {
      setError(state.id === null ? "Write something, or press Cancel." : "Note is empty. Use Delete to remove it.");
      return;
    }
    try {
      if (state.id === null) {
        await invoke("pin_add", {
          docKey,
          page: state.page,
          x: state.x,
          y: state.y,
          body: text,
        });
      } else {
        await invoke("pin_update", { id: state.id, body: text });
      }
      onClose(true);
    } catch (e) {
      setError(String(e));
    }
  }

  async function remove() {
    if (state.id === null) return;
    try {
      await invoke("pin_delete", { id: state.id });
      onClose(true);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div
      role="dialog"
      aria-label="Note"
      style={{
        position: "fixed",
        left,
        top,
        width: WIDTH,
        zIndex: 80,
        padding: 10,
        background: "var(--bg-panel)",
        border: "1px solid var(--border)",
        borderRadius: 6,
        boxShadow: "0 6px 20px rgba(0, 0, 0, 0.5)",
      }}
    >
      <textarea
        autoFocus
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && e.ctrlKey) save();
          if (e.key === "Escape") onClose(false);
        }}
        placeholder="Note…"
        rows={5}
        style={{
          width: "100%",
          boxSizing: "border-box",
          font: "inherit",
          color: "var(--text)",
          background: "var(--bg-app)",
          border: "1px solid var(--border)",
          borderRadius: 4,
          padding: 6,
          resize: "vertical",
        }}
      />
      {error && <div style={{ color: "var(--danger)", marginTop: 4 }}>{error}</div>}
      <div style={{ display: "flex", gap: 6, marginTop: 8 }}>
        {state.id !== null && <button onClick={remove}>Delete</button>}
        <button onClick={() => onClose(false)} style={{ marginLeft: "auto" }}>
          Cancel
        </button>
        <button onClick={save}>Save</button>
      </div>
    </div>
  );
}