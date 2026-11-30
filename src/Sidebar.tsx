import { useState } from "react";
import Thumbnails from "./Thumbnails";
import OutlinePanel from "./OutlinePanel";
import MarksPanel from "./MarksPanel";
import type { Highlight } from "./Highlights";
import type { Pin } from "./StickyNotes";

export default function Sidebar({
  docId,
  pageCount,
  firstPageSize,
  sizes = [],
  current,
  onSelect,
  mainBusyRef,
  highlights = [],
  pins = [],
}: {
  docId: number;
  pageCount: number;
  firstPageSize: [number, number];
  sizes?: [number, number][];
  current: number;
  onSelect: (index: number) => void;
  mainBusyRef: { current: boolean };
  highlights?: Highlight[];
  pins?: Pin[];
}) {
  const [tab, setTab] = useState<"pages" | "outline" | "marks">("pages");
  const marks = highlights.length + pins.length;

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%", flexShrink: 0 }}>
      <div style={{ display: "flex", gap: 4, padding: "0 0 6px" }}>
        <button
          onClick={() => setTab("pages")}
          style={{ background: tab === "pages" ? "var(--accent)" : undefined }}
        >
          Pages
        </button>
        <button
          onClick={() => setTab("outline")}
          style={{ background: tab === "outline" ? "var(--accent)" : undefined }}
        >
          Outline
        </button>
        <button
          onClick={() => setTab("marks")}
          style={{ background: tab === "marks" ? "var(--accent)" : undefined }}
        >
          Marks{marks > 0 ? ` (${marks})` : ""}
        </button>
      </div>
      <div style={{ flex: 1, minHeight: 0 }}>
        {tab === "pages" ? (
          <Thumbnails
            docId={docId}
            pageCount={pageCount}
            firstPageSize={firstPageSize}
            sizes={sizes}
            current={current}
            onSelect={onSelect}
            mainBusyRef={mainBusyRef}
          />
        ) : tab === "outline" ? (
          <OutlinePanel docId={docId} current={current} onGoTo={onSelect} />
        ) : (
          <MarksPanel highlights={highlights} pins={pins} current={current} onGoTo={onSelect} />
        )}
      </div>
    </div>
  );
}