use pdfium_render::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::ipc::Response;
use tauri::State;

/// After this many page touches (renders + size lookups) the document is reopened,
/// because PDFium keeps roughly 1.5 MB per touched page until the document is dropped.
/// Measured on one image-heavy 101 MB PDF; tune with other documents.
const RECYCLE_AFTER: u32 = 60;

/// PDFium can only be bound once per process, so it lives here, shared.
static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();

static PDFIUM_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Where pdfium.dll lives. Set once at startup (see lib.rs); falls back to the source tree in dev.
pub fn set_pdfium_dir(dir: PathBuf) {
    let _ = PDFIUM_DIR.set(dir);
}

fn pdfium_dir() -> PathBuf {
    PDFIUM_DIR
        .get()
        .cloned()
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("pdfium"))
}

fn pdfium() -> Result<&'static Pdfium, String> {
    PDFIUM
        .get_or_init(|| {
            Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&pdfium_dir()))
                .map(Pdfium::new)
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| e.clone())
}

struct OpenPdf {
    path: String,
    document: PdfDocument<'static>,
    /// Pages touched since the document was last (re)opened.
    touched: u32,
}

/// Records page touches and reopens the document when too many have piled up.
fn touch(entry: &mut OpenPdf, pages: u32) -> Result<(), String> {
    entry.touched += pages;
    if entry.touched >= RECYCLE_AFTER {
        let t0 = std::time::Instant::now();
        let fresh = pdfium()?
            .load_pdf_from_file(&entry.path, None)
            .map_err(|e| e.to_string())?;
        entry.document = fresh; // the old document is dropped here
        entry.touched = 0;
        eprintln!("[recycle] reopened in {:?}", t0.elapsed());
    }
    Ok(())
}

/// All open PDFs, keyed by a numeric id the frontend holds on to.
#[derive(Default)]
pub struct DocRegistry {
    docs: Mutex<HashMap<u32, OpenPdf>>,
    next_id: AtomicU32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedDoc {
    id: u32,
    page_count: u32,
    /// [width, height] of page 1 in PDF points (1/72 inch)
    first_page_size: [f32; 2],
}

#[tauri::command]
pub fn open_pdf(path: String, registry: State<'_, DocRegistry>) -> Result<OpenedDoc, String> {
    let t0 = std::time::Instant::now();
    let document = pdfium()?
        .load_pdf_from_file(&path, None)
        .map_err(|e| e.to_string())?;
    let t_load = t0.elapsed();
    let (page_count, first_page_size) = {
        let pages = document.pages();
        let count = pages.len() as u32;
        if count == 0 {
            return Err("this PDF has no pages".into());
        }
        let r = pages.page_size(0).map_err(|e| e.to_string())?;
        (count, [r.width().value, r.height().value])
    };
    eprintln!(
        "[open] {} pages | load {:?} | first page size {:?}",
        page_count,
        t_load,
        t0.elapsed() - t_load
    );
    let id = registry.next_id.fetch_add(1, Ordering::Relaxed) + 1;
    registry
        .docs
        .lock()
        .map_err(|e| e.to_string())?
        .insert(id, OpenPdf { path, document, touched: 1 });
    Ok(OpenedDoc { id, page_count, first_page_size })
}

#[tauri::command]
pub fn close_pdf(id: u32, registry: State<'_, DocRegistry>) {
    if let Ok(mut docs) = registry.docs.lock() {
        docs.remove(&id); // dropping the document releases it
    }
}

/// Sizes (in PDF points) for pages start..start+count, clipped to the page count.
#[tauri::command]
pub fn page_sizes(
    id: u32,
    start: u32,
    count: u32,
    registry: State<'_, DocRegistry>,
) -> Result<Vec<[f32; 2]>, String> {
    let mut docs = registry.docs.lock().map_err(|e| e.to_string())?;
    let entry = docs.get_mut(&id).ok_or("document is not open")?;
    let out = {
        let pages = entry.document.pages();
        let end = (start + count).min(pages.len() as u32);
        let mut out = Vec::new();
        for i in start..end {
            let r = pages.page_size(i as _).map_err(|e| e.to_string())?;
            out.push([r.width().value, r.height().value]);
        }
        out
    };
    touch(entry, out.len() as u32)?;
    Ok(out)
}

#[tauri::command]
pub fn render_page(
    id: u32,
    page_index: u16,
    width: i32,
    registry: State<'_, DocRegistry>,
) -> Result<Response, String> {
    render(&registry, id, page_index, width)
        .map(Response::new)
        .map_err(|e| e.to_string())
}

/// Returns [width: u32 LE][height: u32 LE][RGBA pixels...]
pub fn render(
    registry: &DocRegistry,
    id: u32,
    page_index: u16,
    width: i32,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut docs = registry.docs.lock().map_err(|e| e.to_string())?;
    let entry = docs.get_mut(&id).ok_or("document is not open")?;
    let out = {
        let page = entry.document.pages().get(page_index.into())?;
        let config = PdfRenderConfig::new().set_target_width(width);
        let image = page.render_with_config(&config)?.as_image()?.to_rgba8();

        let mut out = Vec::with_capacity(8 + image.as_raw().len());
        out.extend_from_slice(&image.width().to_le_bytes());
        out.extend_from_slice(&image.height().to_le_bytes());
        out.extend_from_slice(image.as_raw());
        out
    };
    touch(entry, 1)?;
    Ok(out)
}

/// Pages with matches for `query` among pages start..start+count: [(page index, match count)].
#[tauri::command]
pub fn search_pages(
    id: u32,
    query: String,
    start: u32,
    count: u32,
    registry: State<'_, DocRegistry>,
) -> Result<Vec<[u32; 2]>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut docs = registry.docs.lock().map_err(|e| e.to_string())?;
    let entry = docs.get_mut(&id).ok_or("document is not open")?;
    let (hits, scanned) = {
        let pages = entry.document.pages();
        let end = (start + count).min(pages.len() as u32);
        let options = PdfSearchOptions::new();
        let mut hits = Vec::new();
        for i in start..end {
            let page = pages.get(i as _).map_err(|e| e.to_string())?;
            let text = page.text().map_err(|e| e.to_string())?;
            let search = text.search(&query, &options).map_err(|e| e.to_string())?;
            let n = search.iter(PdfSearchDirection::SearchForward).count() as u32;
            if n > 0 {
                hits.push([i, n]);
            }
        }
        (hits, end.saturating_sub(start))
    };
    touch(entry, scanned)?;
    Ok(hits)
}

// ---- Page geometry -------------------------------------------------------------------------
// PDFium reports text positions in the page's raw coordinate space. The page is DISPLAYED with its
// rotation and crop box applied, so every rectangle that crosses the Rust/React boundary goes
// through these two functions. Display rectangles are [left, top, width, height] in points,
// measured from the top-left corner of the displayed page.

/// Resolution used for the conversions: high enough that rounding to whole pixels is far below 1 pt.
const DISPLAY_PX: i32 = 4096;

fn display_config() -> PdfRenderConfig {
    PdfRenderConfig::new().set_target_width(DISPLAY_PX)
}

fn to_display(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
    k: f32,
    rect: &PdfRect,
) -> Option<[f32; 4]> {
    let (x1, y1) = page.points_to_pixels(rect.left(), rect.bottom(), config).ok()?;
    let (x2, y2) = page.points_to_pixels(rect.right(), rect.top(), config).ok()?;
    let (l, r) = (x1.min(x2), x1.max(x2));
    let (t, b) = (y1.min(y2), y1.max(y2));
    Some([l as f32 * k, t as f32 * k, (r - l) as f32 * k, (b - t) as f32 * k])
}

fn from_display(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
    k: f32,
    r: [f32; 4],
) -> Option<PdfRect> {
    let [l, t, w, h] = r;
    let (x1, y1) = page
        .pixels_to_points((l / k).round() as Pixels, (t / k).round() as Pixels, config)
        .ok()?;
    let (x2, y2) = page
        .pixels_to_points(((l + w) / k).round() as Pixels, ((t + h) / k).round() as Pixels, config)
        .ok()?;
    let (left, right) = (x1.value.min(x2.value), x1.value.max(x2.value));
    let (bottom, top) = (y1.value.min(y2.value), y1.value.max(y2.value));
    Some(PdfRect::new_from_values(bottom, left, top, right))
}

/// How the page's text runs on screen: 0 = left to right, 90 = top to bottom,
/// 180 = right to left (upside down), 270 = bottom to top. Worked out from where the page's
/// own x-axis points once rotation is applied.
fn page_rotation(page: &PdfPage<'_>, config: &PdfRenderConfig) -> u16 {
    let origin = page.points_to_pixels(PdfPoints::new(0.0), PdfPoints::new(0.0), config);
    let along_x = page.points_to_pixels(PdfPoints::new(100.0), PdfPoints::new(0.0), config);
    match (origin, along_x) {
        (Ok((x0, y0)), Ok((x1, y1))) => {
            let (dx, dy) = (x1 - x0, y1 - y0);
            if dx.abs() >= dy.abs() {
                if dx >= 0 {
                    0
                } else {
                    180
                }
            } else if dy >= 0 {
                90
            } else {
                270
            }
        }
        _ => 0,
    }
}

/// Match rectangles on one page as [left, top, width, height] in displayed-page points.
#[tauri::command]
pub fn page_matches(
    id: u32,
    page_index: u32,
    query: String,
    registry: State<'_, DocRegistry>,
) -> Result<Vec<[f32; 4]>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut docs = registry.docs.lock().map_err(|e| e.to_string())?;
    let entry = docs.get_mut(&id).ok_or("document is not open")?;
    let rects = {
        let pages = entry.document.pages();
        let page = pages.get(page_index as _).map_err(|e| e.to_string())?;
        let config = display_config();
        let k = page.width().value / DISPLAY_PX as f32;
        let text = page.text().map_err(|e| e.to_string())?;
        let options = PdfSearchOptions::new();
        let search = text.search(&query, &options).map_err(|e| e.to_string())?;
        let mut rects: Vec<[f32; 4]> = Vec::new();
        for segments in search.iter(PdfSearchDirection::SearchForward) {
            for segment in segments.iter() {
                if let Some(r) = to_display(&page, &config, k, &segment.bounds()) {
                    rects.push(r);
                }
            }
        }
        rects
    };
    touch(entry, 1)?;
    Ok(rects)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSegment {
    text: String,
    /// Rectangle in displayed-page points, measured from the top-left corner.
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    /// Direction the text runs on screen: 0, 90, 180 or 270 (see page_rotation).
    rotation: u16,
}

/// All text segments on one page, for the selectable text layer.
#[tauri::command]
pub fn page_text(
    id: u32,
    page_index: u32,
    registry: State<'_, DocRegistry>,
) -> Result<Vec<TextSegment>, String> {
    let mut docs = registry.docs.lock().map_err(|e| e.to_string())?;
    let entry = docs.get_mut(&id).ok_or("document is not open")?;
    let out = {
        let pages = entry.document.pages();
        let page = pages.get(page_index as _).map_err(|e| e.to_string())?;
        let config = display_config();
        let k = page.width().value / DISPLAY_PX as f32;
        let rotation = page_rotation(&page, &config);
        let text = page.text().map_err(|e| e.to_string())?;
        let segments = text.segments();
        let mut out: Vec<TextSegment> = Vec::new();
        for segment in segments.iter() {
            let s = segment.text();
            if s.trim().is_empty() {
                continue;
            }
            if let Some([left, top, width, height]) =
                to_display(&page, &config, k, &segment.bounds())
            {
                out.push(TextSegment { text: s, left, top, width, height, rotation });
            }
        }
        out
    };
    touch(entry, 1)?;
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineItem {
    title: String,
    /// 0-based page index, if the bookmark points at a page
    page: Option<u32>,
    depth: u32,
}

fn walk_outline(node: Option<PdfBookmark<'_>>, depth: u32, out: &mut Vec<OutlineItem>) {
    let mut node = node;
    while let Some(bookmark) = node {
        // Hard cap so a malformed or looping outline can't run forever.
        if out.len() >= 5000 {
            return;
        }
        let title = bookmark.title().unwrap_or_default();
        let page = bookmark
            .destination()
            .and_then(|d| d.page_index().ok())
            .map(|p| p as u32);
        out.push(OutlineItem { title, page, depth });
        if depth < 12 {
            walk_outline(bookmark.first_child(), depth + 1, out);
        }
        node = bookmark.next_sibling();
    }
}

/// The document's bookmark tree, flattened in reading order with nesting depth.
#[tauri::command]
pub fn document_outline(
    id: u32,
    registry: State<'_, DocRegistry>,
) -> Result<Vec<OutlineItem>, String> {
    let docs = registry.docs.lock().map_err(|e| e.to_string())?;
    let entry = docs.get(&id).ok_or("document is not open")?;
    let mut out = Vec::new();
    walk_outline(entry.document.bookmarks().root(), 0, &mut out);
    Ok(out)
}

fn same_file(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a.eq_ignore_ascii_case(b),
    }
}

/// Splits a stored mark colour into (style, text rotation, colour name).
/// "green" = highlight, "u:green" = underline, "s90:blue" = strikethrough on 90-degree text.
fn parse_mark(color: &str) -> (&'static str, u16, &str) {
    let first = color.chars().next();
    if matches!(first, Some('u') | Some('s')) {
        if let Some(colon) = color.find(':') {
            let digits = &color[1..colon];
            if digits.chars().all(|c| c.is_ascii_digit()) {
                let rot = digits.parse::<u16>().unwrap_or(0);
                let style = if first == Some('u') { "underline" } else { "strike" };
                return (style, rot, &color[colon + 1..]);
            }
        }
    }
    ("highlight", 0, color)
}

/// The rectangle to draw for a mark, in displayed-page points. Highlights fill the whole text
/// rectangle; underlines and strikethroughs are thin bars along the text, on the correct side
/// for the direction the text runs.
fn mark_rect(style: &str, rot: u16, l: f32, t: f32, w: f32, h: f32) -> [f32; 4] {
    if style == "highlight" {
        return [l, t, w, h];
    }
    let text_height = if rot == 90 || rot == 270 { w } else { h };
    let th = (text_height * 0.07).max(0.8);
    // Position across the text, as a fraction measured from the top of the letters.
    let c = if style == "underline" { 0.915 } else { 0.52 };
    match rot {
        90 => {
            let xc = l + (1.0 - c) * w;
            [xc - th / 2.0, t, th, h]
        }
        270 => {
            let xc = l + c * w;
            [xc - th / 2.0, t, th, h]
        }
        180 => {
            let yc = t + (1.0 - c) * h;
            [l, yc - th / 2.0, w, th]
        }
        _ => {
            let yc = t + c * h;
            [l, yc - th / 2.0, w, th]
        }
    }
}

/// Writes a NEW pdf with the stored marks (highlights, underlines, strikethroughs) drawn into
/// the pages. The original is never modified.
#[tauri::command]
pub fn export_with_highlights(
    id: u32,
    doc_key: String,
    out_path: String,
    registry: State<'_, DocRegistry>,
    db: State<'_, crate::subtext::SubtextDb>,
) -> Result<usize, String> {
    let src = {
        let docs = registry.docs.lock().map_err(|e| e.to_string())?;
        docs.get(&id).ok_or("document is not open")?.path.clone()
    };
    if same_file(&src, &out_path) {
        return Err("Choose a new file name: the original is never overwritten.".into());
    }
    let highlights = crate::subtext::highlights_for(&db, &doc_key)?;
    if highlights.is_empty() {
        return Err("This document has no highlights to export.".into());
    }

    // Group by page so each page is opened and edited once.
    let mut by_page: std::collections::BTreeMap<i64, Vec<([f32; 4], String)>> =
        std::collections::BTreeMap::new();
    for (page, rects, color) in highlights {
        for r in rects {
            by_page.entry(page).or_default().push((r, color.clone()));
        }
    }

    // A separate copy of the document, so the one on screen is untouched.
    let document = pdfium()?
        .load_pdf_from_file(&src, None)
        .map_err(|e| e.to_string())?;
    let pages = document.pages();
    let config = display_config();
    let mut count = 0usize;
    for (page_index, items) in &by_page {
        let mut page = pages.get(*page_index as _).map_err(|e| e.to_string())?;
        let k = page.width().value / DISPLAY_PX as f32;
        for ([left, top, width, height], color) in items {
            let (style, rot, name) = parse_mark(color);
            let (r, g, b) = match name {
                "green" => (80, 220, 120),
                "pink" => (255, 105, 180),
                "blue" => (80, 160, 255),
                _ => (255, 213, 0),
            };
            let alpha = if style == "highlight" { 100u8 } else { 230u8 };

            // The mark as it appears on the displayed page, in displayed-page points...
            let shown = mark_rect(style, rot, *left, *top, *width, *height);
            // ...converted back to the page's raw coordinates, undoing rotation and crop offset.
            let Some(rect) = from_display(&page, &config, k, shown) else {
                continue;
            };
            page.objects_mut()
                .create_path_object_rect(rect, None, None, Some(PdfColor::new(r, g, b, alpha)))
                .map_err(|e| e.to_string())?;
            count += 1;
        }
        page.regenerate_content().map_err(|e| e.to_string())?;
    }
    document.save_to_file(&out_path).map_err(|e| e.to_string())?;
    eprintln!("[export] {count} mark rectangles written to {out_path:?}");
    Ok(count)
}

/// Closes every open document. Called at startup so a reloaded window starts clean.
#[tauri::command]
pub fn close_all_pdfs(registry: State<'_, DocRegistry>) {
    if let Ok(mut docs) = registry.docs.lock() {
        docs.clear();
    }
}