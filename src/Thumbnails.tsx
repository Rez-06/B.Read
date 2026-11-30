import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

const THUMB_W = 120; // CSS px
const PAD = 8;
const LABEL = 20;
const MAX_THUMBS = 40; // bitmaps kept in memory
const BUFFER = 2; // extra rows rendered above/below the visible ones

type Size = [number, number];
type Entry = { bitmap: ImageBitmap; wPx: number };

/** The largest size with the page's own shape that fits in the thumbnail box. */
function fit(size: Size, boxW: number, boxH: number) {
  const s = Math.min(boxW / size[0], boxH / size[1]);
  return { w: Math.max(1, Math.round(size[0] * s)), h: Math.max(1, Math.round(size[1] * s)) };
}

function ThumbBitmap({ bitmap, width, height }: { bitmap: ImageBitmap; width: number; height: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    try {
      c.width = bitmap.width;
      c.height = bitmap.height;
      c.getContext("2d")!.drawImage(bitmap, 0, 0);
    } catch {
      // bitmap was evicted while the row was leaving the screen
    }
  }, [bitmap]);
  return <canvas ref={ref} style={{ width, height, display: "block" }} />;
}

export default function Thumbnails({
  docId,
  pageCount,
  firstPageSize,
  sizes = [],
  current,
  onSelect,
  mainBusyRef,
}: {
  docId: number;
  pageCount: number;
  firstPageSize: Size;
  sizes?: Size[];
  current: number;
  onSelect: (index: number) => void;
  mainBusyRef: { current: boolean };
}) {
  // Rows are a fixed height (the box fits page 1's shape); each page is fitted inside it.
  const thumbH = Math.round((THUMB_W * firstPageSize[1]) / firstPageSize[0]);
  const rowH = thumbH + LABEL + PAD * 2;

  const scrollRef = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState<[number, number]>([0, 10]);
  const rangeRef = useRef<[number, number]>([0, 10]);
  const cacheRef = useRef(new Map<number, Entry>());
  const [version, setVersion] = useState(0);
  const aliveRef = useRef(true);
  const loopRef = useRef(false);
  const sizesRef = useRef(sizes);
  sizesRef.current = sizes;

  const sizeOf = (i: number): Size => sizesRef.current[i] ?? firstPageSize;

  const update = useCallback(() => {
    const el = scrollRef.current;
    if (!el) return;
    const first = Math.max(0, Math.floor(el.scrollTop / rowH) - BUFFER);
    const last = Math.min(pageCount - 1, Math.ceil((el.scrollTop + el.clientHeight) / rowH) + BUFFER);
    rangeRef.current = [first, last];
    setRange((prev) => (prev[0] === first && prev[1] === last ? prev : [first, last]));
  }, [rowH, pageCount]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, [update]);

  // Free every bitmap when the sidebar goes away.
  useEffect(() => {
    aliveRef.current = true;
    const cache = cacheRef.current;
    return () => {
      aliveRef.current = false;
      cache.forEach((e) => e.bitmap.close());
      cache.clear();
    };
  }, []);

  // Keep the current page's row in view when the document is scrolled.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const top = current * rowH;
    if (top < el.scrollTop || top + rowH > el.scrollTop + el.clientHeight) {
      el.scrollTop = Math.max(0, top - el.clientHeight / 2 + rowH / 2);
    }
  }, [current, rowH]);

  // Render loop: one thumbnail at a time, only while the main view is idle.
  const pump = useCallback(async () => {
    if (loopRef.current) return;
    loopRef.current = true;
    const cache = cacheRef.current;
    try {
      while (aliveRef.current) {
        if (mainBusyRef.current) {
          await new Promise((r) => setTimeout(r, 40));
          continue;
        }
        const [first, last] = rangeRef.current;
        let next = -1;
        let wanted = 0;
        for (let i = first; i <= last; i++) {
          const w = Math.round(fit(sizeOf(i), THUMB_W, thumbH).w * window.devicePixelRatio);
          const entry = cache.get(i);
          if (!entry || entry.wPx !== w) {
            next = i;
            wanted = w;
            break;
          }
        }
        if (next < 0) break;

        const buf = await invoke<ArrayBuffer>("render_page", {
          id: docId,
          pageIndex: next,
          width: wanted,
        });
        const view = new DataView(buf);
        const w = view.getUint32(0, true);
        const h = view.getUint32(4, true);
        const bitmap = await createImageBitmap(
          new ImageData(new Uint8ClampedArray(buf, 8, w * h * 4), w, h),
        );
        if (!aliveRef.current) {
          bitmap.close();
          break;
        }
        cache.get(next)?.bitmap.close();
        cache.set(next, { bitmap, wPx: wanted });

        const [f2, l2] = rangeRef.current;
        for (const key of cache.keys()) {
          if (cache.size <= MAX_THUMBS) break;
          if (key >= f2 && key <= l2) continue;
          cache.get(key)!.bitmap.close();
          cache.delete(key);
        }
        setVersion((v) => v + 1);
      }
    } catch {
      // document closed or a page failed to render
    } finally {
      loopRef.current = false;
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [docId, mainBusyRef, thumbH]);

  useEffect(() => {
    pump();
  }, [pump, range, version, sizes]);

  const rows: number[] = [];
  for (let i = range[0]; i <= range[1]; i++) rows.push(i);

  return (
    <div
      ref={scrollRef}
      onScroll={update}
      style={{
        width: THUMB_W + PAD * 2 + 12,
        flexShrink: 0,
        height: "100%",
        overflowY: "auto",
        background: "#1b1b1b",
      }}
    >
      <div style={{ position: "relative", height: pageCount * rowH }}>
        {rows.map((i) => {
          const entry = cacheRef.current.get(i);
          const f = fit(sizeOf(i), THUMB_W, thumbH);
          return (
            <div
              key={i}
              onClick={() => onSelect(i)}
              style={{
                position: "absolute",
                top: i * rowH,
                left: 0,
                right: 0,
                height: rowH,
                padding: PAD,
                boxSizing: "border-box",
                cursor: "pointer",
                background: i === current ? "#34507a" : "transparent",
                textAlign: "center",
                fontSize: 12,
              }}
            >
              <div
                style={{
                  width: THUMB_W,
                  height: thumbH,
                  margin: "0 auto",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <div style={{ width: f.w, height: f.h, background: "#8a8a8a" }}>
                  {entry && <ThumbBitmap bitmap={entry.bitmap} width={f.w} height={f.h} />}
                </div>
              </div>
              <div style={{ height: LABEL, lineHeight: `${LABEL}px` }}>{i + 1}</div>
            </div>
          );
        })}
      </div>
    </div>
  );
}