import type { Highlight } from "./Highlights";
import type { Pin } from "./StickyNotes";

export const MARKS_WIDTH = 240;

const SOLID: Record<string, string> = {
  yellow: "#ffd500",
  green: "#50dc78",
  pink: "#ff69b4",
  blue: "#50a0ff",
};

type Row = {
  key: string;
  page: number; // 0-based
  order: number;
  kind: "highlight" | "underline" | "strike" | "note";
  color: string;
  text: string;
};

function describe(h: Highlight): Row {
  const style = h.color.startsWith("u:") ? "underline" : h.color.startsWith("s:") ? "strike" : "highlight";
  const name = style === "highlight" ? h.color : h.color.slice(2);
  return {
    key: `h${h.id}`,
    page: h.page,
    order: h.id,
    kind: style,
    color: SOLID[name] ?? SOLID.yellow,
    text: h.text,
  };
}

const LABEL: Record<Row["kind"], string> = {
  highlight: "Highlight",
  underline: "Underline",
  strike: "Strikethrough",
  note: "Note",
};

export default function MarksPanel({
  highlights,
  pins,
  current,
  onGoTo,
}: {
  highlights: Highlight[];
  pins: Pin[];
  current: number; // 0-based
  onGoTo: (index: number) => void;
}) {
  const rows: Row[] = [
    ...highlights.map(describe),
    ...pins.map<Row>((p) => ({
      key: `p${p.id}`,
      page: p.page,
      order: 1_000_000 + p.id,
      kind: "note",
      color: SOLID.yellow,
      text: p.body,
    })),
  ].sort((a, b) => a.page - b.page || a.order - b.order);

  return (
    <div
      style={{
        width: MARKS_WIDTH,
        height: "100%",
        overflowY: "auto",
        background: "#1b1b1b",
      }}
    >
      {rows.length === 0 && (
        <div style={{ padding: 8, color: "var(--text-dim)" }}>
          No highlights, underlines or notes in this document yet.
        </div>
      )}
      {rows.map((r) => (
        <div
          key={r.key}
          onClick={() => onGoTo(r.page)}
          title={r.text}
          style={{
            padding: "6px 8px",
            cursor: "pointer",
            borderLeft: `4px solid ${r.color}`,
            background: r.page === current ? "var(--accent)" : "transparent",
            marginBottom: 2,
          }}
        >
          <div style={{ fontSize: 12, color: "var(--text-dim)" }}>
            {LABEL[r.kind]} · page {r.page + 1}
          </div>
          <div
            style={{
              display: "-webkit-box",
              WebkitLineClamp: 2,
              WebkitBoxOrient: "vertical",
              overflow: "hidden",
              overflowWrap: "anywhere",
            }}
          >
            {r.text.trim() || "(no text)"}
          </div>
        </div>
      ))}
    </div>
  );
}