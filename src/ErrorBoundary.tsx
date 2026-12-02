import React from "react";

export class ErrorBoundary extends React.Component<{ children: React.ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error(error, info.componentStack);
  }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div style={{ padding: 40, fontFamily: "Segoe UI, Malgun Gothic, sans-serif", color: "var(--t-2A1B47)" }}>
        <h2 style={{ fontWeight: 600 }}>화면을 표시하는 중 문제가 발생했습니다</h2>
        <pre style={{ whiteSpace: "pre-wrap", background: "var(--t-F7F4FD)", padding: 12, borderRadius: 6, fontSize: 12, maxHeight: 300, overflow: "auto" }}>{String(this.state.error?.stack ?? this.state.error)}</pre>
        <button style={{ padding: "6px 16px", background: "var(--c-accent)", color: "#fff", border: 0, borderRadius: 4 }} onClick={() => this.setState({ error: null })}>
          다시 시도
        </button>
        <span style={{ marginLeft: 12, color: "var(--t-7A6D90)", fontSize: 12 }}>열린 문서는 유지됩니다. 문제가 반복되면 내용을 알려주세요.</span>
      </div>
    );
  }
}
