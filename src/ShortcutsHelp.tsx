const ROWS: [string, string][] = [
  ["Ctrl+O", "Open PDF"],
  ["Ctrl+W", "Close current tab"],
  ["Ctrl+Tab / Ctrl+Shift+Tab", "Next / previous tab"],
  ["Ctrl+F", "Search in document"],
  ["Ctrl+G", "Go to page"],
  ["↑ ↓ PageUp PageDown Home End", "Scroll the document"],
  ["Ctrl+ +  /  Ctrl+ −  /  Ctrl+0", "Zoom in / out / actual size"],
  ["Ctrl+mouse wheel", "Zoom"],
  ["Ctrl+Enter", "Save a Subtext entry or edit"],
  ["Esc", "Close a panel, menu or this list"],
  ["F1", "Show or hide this list"],
];

export default function ShortcutsHelp({ onClose }: { onClose: () => void }) {
  return (
    <div
      onClick={onClose}
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 100,
        background: "rgba(0, 0, 0, 0.55)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Keyboard shortcuts"
        style={{
          background: "var(--bg-panel)",
          border: "1px solid var(--border)",
          borderRadius: 6,
          padding: "16px 20px",
          minWidth: 420,
          maxWidth: "90vw",
        }}
      >
        <div style={{ fontWeight: 600, marginBottom: 10 }}>Keyboard shortcuts</div>
        <table style={{ borderCollapse: "collapse", width: "100%" }}>
          <tbody>
            {ROWS.map(([keys, what]) => (
              <tr key={keys}>
                <td style={{ padding: "3px 16px 3px 0", whiteSpace: "nowrap", color: "var(--text-dim)" }}>
                  {keys}
                </td>
                <td style={{ padding: "3px 0" }}>{what}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <div style={{ marginTop: 12, textAlign: "right" }}>
          <button onClick={onClose}>Close</button>
        </div>
      </div>
    </div>
  );
}