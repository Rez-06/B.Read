# B.Read (Better Read) - DEVELOPMENT

Unified desktop office app. PDF-first MVP; DOCX/PPTX later (read-only first).
Stack: Tauri 2 + Rust, React + TypeScript, pdfium-render 0.9.5 (pdfium.dll in src-tauri/pdfium/), SQLite (rusqlite, bundled).

## Status (what works, verified by hand)
- PDF viewer: continuous scroll, virtualized pages, 12-page bitmap cache, zoom 25-400% (fit width, Ctrl+wheel, Ctrl +/-/0), page box, keyboard nav.
- Page sizes load lazily in the background (reading all up front took 6-8 s on a 362-page PDF).
- Left sidebar with Pages (thumbnails, 40-bitmap cache, load only while the main view is idle) and Outline (PDF bookmarks, current-section highlight).
- Text search across the whole document (chunked, cancellable, Bangla confirmed), result list, prev/next hit page, yellow match highlights on pages.
- Selectable text layer (transparent text over glyphs); selection drawn as even line bands; copy works incl. Bangla; clicking blank space clears the selection.
- User highlights (4 colours, colour picker), stored in SQLite by file fingerprint; Unhighlight.
- Tabs for multiple documents; only the active viewer is mounted; page+zoom restored per tab; session (tabs, pages, zoom, active tab) restored at startup.
- Read & Subtext v1: right panel with Transcript/Notes, manual entries with page + optional time, edit/delete, filter box, click to jump, current-page highlight. SQLite at %APPDATA%\com.lenovo.bread\bread.db, keyed by SHA-256 of file contents (path-keyed entries are adopted on first open).
- Icon toolbar with delayed tooltips (lucide-react), shell with fixed title bar, design tokens in src/styles.css.
- Open files from outside: single-instance plugin; a second launch hands its PDF paths to the running window; launch arguments are picked up at startup. Installed build is offered in Windows "Open with" (bundle.fileAssociations for pdf).
- Windows installer (NSIS) bundles pdfium.dll via bundle.resources; installed app tested with the source-tree DLL absent.
- transcript import (.txt with optional # page N markers and times, and .srt), previewed before saving
- pin transcript entries to the current page (⇥), moving the following entries that share the old page
- keyboard shortcuts (Ctrl+O/W/Tab/F/G, F1 help screen); F5 and Ctrl+R blocked
- underline and strikethrough, drawn from the same selection rectangles as highlights; sticky notes (placed pins with popover editor), stored in SQLite by fingerprint
- Marks tab in the sidebar listing highlights, underlines, strikethroughs and sticky notes, with click-to-jump
- error boundaries around the document view and the whole app; all documents closed at startup so a reload starts clean
## Architecture
- Rust: src-tauri/src/pdf.rs (PDFium bound once in a OnceLock; DocRegistry = id -> open document; touch() recycles a document after 60 page touches), subtext.rs (SQLite: entries, highlights, session; file fingerprint), lib.rs (setup, single instance, launch args, commands).
- Frontend: App.tsx (tabs, session, open-files), ContinuousView.tsx (main viewer), Toolbar.tsx, Sidebar.tsx (Thumbnails.tsx, OutlinePanel.tsx), SearchBar.tsx, MatchOverlay.tsx, TextLayer.tsx, SelectionBands.tsx, Highlights.tsx, ColorPicker.tsx, IconButton.tsx, SubtextPanel.tsx.
- Page pixels: Rust returns [w u32 LE][h u32 LE][RGBA] over invoke(); drawn via ImageBitmap on canvas.

## Decisions and measured findings
- Rust render ~7-19 ms/page; invoke() and custom protocol both ~60-100 ms per 4 MB page (about 17 ms per MB transferred). PNG/JPEG compression did not beat raw. Kept raw RGBA over invoke().
- PDFium retains ~1.6 MB per touched page until the document is dropped. Fix: reopen the file after RECYCLE_AFTER = 60 touches (measured on one image-heavy 101 MB PDF only; tune with others).
- [profile.dev.package."*"] opt-level = 3 so dependency timings in dev are meaningful. Render width capped at 1800 px.
- Originals are never modified; annotations live in SQLite, not in the PDF.
- identifier "com.lenovo.bread" must NOT change: it decides the AppData folder holding bread.db.
- Release, installed (measured): installer 11.4 MB, installed folder 38 MB, startup under 1 s, bread.exe 3.8 MB idle / 34 MB with a 294-page PDF, webview about 141 MB (state when measured unconfirmed).

## Known issues / limits
- Highlight and text-layer rectangles assume unrotated pages with no crop offset (checked on several PDFs, not rotated/cropped ones).
- Selection ends inside a word can be off by about a letter. Bangla copy gives the PDF's own text; a PDF with bad embedded text copies badly in every reader.
- Copy order follows the PDF's text order (multi-column pages may copy out of order).
- Thumbnails assume every page has page 1's shape.
- Fingerprint changes if the file's bytes change (re-saved PDFs look like new documents).
- Starting a second Subtext edit silently discards an unsaved first one.
- Session saves 0.6 s after the last change; closing sooner loses that last move.
- Installer is unsigned (Windows may warn). PDFium licence file not yet shipped; verify terms before sharing.
- Dev and installed builds share one single-instance lock; close one before testing the other.
- Toolbar is an interim design; real ribbon not built.

## Not built yet
Edit/overlay mode, writing annotations into the PDF, underline/strikethrough/notes/shapes, recent files, light theme, settings, shortcut help, ribbon, DOCX/PPTX.

## Commands
- Run: `bun tauri dev` (project root). Check Rust only: `cargo check` (from src-tauri).
- Test the exe without Tauri's dev command: run `bun run dev` in one window, then `src-tauri\target\debug\bread.exe "path\to\file.pdf"` in another.
- Installer: `bun tauri build`, then src-tauri\target\release\bundle\nsis\. Close the dev app first.
- PDFium: pdfium.dll in src-tauri/pdfium/ (from bblanchon/pdfium-binaries, pdfium-win-x64).
- Database path is printed at startup on a [db] line.

## Next
Decide the next feature (see chat): transcript import, more annotation types, or the edit/overlay mode.