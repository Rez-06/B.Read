export type ParsedEntry = {
  kind: "transcript";
  page: number; // 1-based
  seconds: number | null;
  body: string;
};
export type ParsedTranscript = { entries: ParsedEntry[]; ignored: number };

const MAX_ENTRIES = 5000;
// "1:30", "1:02:03", "[1:30]", "(1:30)", optionally followed by - or : and the text
const TIME = /^[[(]?(?:(\d{1,2}):)?(\d{1,2}):(\d{2})(?:[.,]\d{1,3})?[\])]?\s*[-–—:]?\s*(.*)$/;
const SRT_TIME = /(\d{1,2}):(\d{2}):(\d{2})[.,]\d{1,3}\s*-->/;
const PAGE = /^\s*(?:#+\s*)?(?:page|p)\s*[:-]?\s*(\d+)\s*$/i;

function secs(h: string | undefined, m: string, s: string): number {
  return (h ? parseInt(h, 10) * 3600 : 0) + parseInt(m, 10) * 60 + parseInt(s, 10);
}

function parseSrt(text: string, startPage: number): ParsedEntry[] {
  const entries: ParsedEntry[] = [];
  for (const block of text.replace(/\r/g, "").split(/\n\s*\n/)) {
    const lines = block
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean);
    const at = lines.findIndex((l) => SRT_TIME.test(l));
    if (at < 0) continue;
    const m = SRT_TIME.exec(lines[at])!;
    const body = lines
      .slice(at + 1)
      .join(" ")
      .trim();
    if (!body) continue;
    entries.push({ kind: "transcript", page: startPage, seconds: secs(m[1], m[2], m[3]), body });
  }
  return entries;
}

function parseText(text: string, startPage: number, pageCount: number) {
  const entries: ParsedEntry[] = [];
  let ignored = 0;
  let page = startPage;
  let last: ParsedEntry | null = null;

  for (const raw of text.replace(/\r/g, "").split("\n")) {
    const line = raw.trim();
    if (!line) {
      last = null; // a blank line ends the current entry
      continue;
    }
    const pm = PAGE.exec(line);
    if (pm) {
      const n = parseInt(pm[1], 10);
      if (n >= 1 && n <= pageCount) page = n;
      else ignored++; // page marker outside this document
      last = null;
      continue;
    }
    const tm = TIME.exec(line);
    if (tm) {
      last = { kind: "transcript", page, seconds: secs(tm[1], tm[2], tm[3]), body: tm[4].trim() };
      entries.push(last);
      continue;
    }
    if (last) {
      last.body = (last.body + "\n" + line).trim();
      continue;
    }
    last = { kind: "transcript", page, seconds: null, body: line };
    entries.push(last);
  }
  return { entries: entries.filter((e) => e.body), ignored };
}

export function parseTranscript(
  text: string,
  startPage: number,
  pageCount: number,
): ParsedTranscript {
  let result: ParsedTranscript;
  if (text.includes("-->")) {
    result = { entries: parseSrt(text, startPage), ignored: 0 };
  } else {
    result = parseText(text, startPage, pageCount);
  }
  if (result.entries.length > MAX_ENTRIES) {
    result = {
      entries: result.entries.slice(0, MAX_ENTRIES),
      ignored: result.ignored + (result.entries.length - MAX_ENTRIES),
    };
  }
  return result;
}