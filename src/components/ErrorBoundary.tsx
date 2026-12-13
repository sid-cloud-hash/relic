import { Component, type ReactNode } from "react";

type ErrorBoundaryState = { failed: boolean };

export class ErrorBoundary extends Component<{ children: ReactNode }, ErrorBoundaryState> {
  state: ErrorBoundaryState = { failed: false };

  static getDerivedStateFromError(): ErrorBoundaryState {
    return { failed: true };
  }

  componentDidCatch() {
    // A thrown message can contain scanned text, so log the event only.
    console.error("RE.LIC interface error");
  }

  render() {
    if (this.state.failed) {
      return (
        <section className="placeholder-view" role="alert" aria-label="Interface error">
          <p className="eyebrow">Interface error</p>
          <h1>The interface stopped unexpectedly.</h1>
          <p className="quiet-note">
            Nothing was sent off this PC. A scan already under way may still finish and save its
            report. Reload to return to your saved reports.
          </p>
          <button type="button" className="button" onClick={() => { window.location.reload(); }}>
            Reload application
          </button>
        </section>
      );
    }
    return this.props.children;
  }
}
