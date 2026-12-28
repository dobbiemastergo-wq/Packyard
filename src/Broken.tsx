import { Component, type ErrorInfo, type ReactNode } from "react";
import { noteError } from "./noteError";

interface Props {
  /** Another page gets another try. */
  page?: string;
  /** For a crash that takes the whole window. Without it, only this part starts again. */
  onReload?: () => void;
  children: ReactNode;
}

/** Shows a way out, in place of a blank window, when drawing a screen fails. */
export class Broken extends Component<Props, { broken: boolean }> {
  state = { broken: false };

  static getDerivedStateFromError() {
    return { broken: true };
  }

  componentDidCatch(error: unknown, info: ErrorInfo) {
    noteError(error);
    noteError(`It broke in:${info.componentStack}`);
  }

  componentDidUpdate(before: Props) {
    if (this.state.broken && before.page !== this.props.page) this.setState({ broken: false });
  }

  render() {
    if (!this.state.broken) return this.props.children;
    return (
      <div className="empty broken" role="alert">
        <h2>Something went wrong</h2>
        <p>Your packs and worlds are fine.</p>
        <button
          className="primary"
          onClick={this.props.onReload ?? (() => this.setState({ broken: false }))}
        >
          Reload
        </button>
      </div>
    );
  }
}
