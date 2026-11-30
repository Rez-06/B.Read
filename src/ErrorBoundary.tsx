import { Component, type ErrorInfo, type ReactNode } from "react";

type Props = { children: ReactNode; title: string; fullScreen?: boolean };
type State = { error: Error | null };

export default class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("[boundary]", error, info.componentStack);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div
        style={{
          margin: this.props.fullScreen ? "15vh auto" : "40px auto",
          width: "min(560px, 90%)",
          padding: 20,
          background: "var(--bg-panel)",
          border: "1px solid var(--border)",
          borderRadius: 6,
        }}
      >
        <div style={{ fontSize: 16, fontWeight: 600, marginBottom: 8 }}>{this.props.title}</div>
        <div style={{ color: "var(--text-dim)", marginBottom: 10 }}>
          Your files, highlights, notes and transcripts are safe: they are stored separately and
          were not changed.
        </div>
        <pre
          style={{
            whiteSpace: "pre-wrap",
            overflowWrap: "anywhere",
            margin: "0 0 12px",
            padding: 8,
            background: "var(--bg-app)",
            borderRadius: 4,
            color: "var(--danger)",
            maxHeight: 160,
            overflow: "auto",
          }}
        >
          {error.message}
        </pre>
        <div style={{ display: "flex", gap: 8 }}>
          <button onClick={() => this.setState({ error: null })}>Try again</button>
          {this.props.fullScreen && (
            <button onClick={() => window.location.reload()}>Reload app</button>
          )}
        </div>
      </div>
    );
  }
}