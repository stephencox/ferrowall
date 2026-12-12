// A page that fails shows its error in place of the page; the menu and header stay.
import { Component, Fragment, type ReactNode } from "react";
import { Failure } from "./states";

interface State {
  error: Error | null;
  /** Bumped by Retry: a new key remounts the page. */
  attempt: number;
}

export class PageBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { error: null, attempt: 0 };

  static getDerivedStateFromError(error: unknown): Partial<State> {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  render() {
    if (this.state.error) {
      return (
        <Failure
          message={this.state.error.message}
          onRetry={() =>
            this.setState(({ attempt }) => ({
              error: null,
              attempt: attempt + 1,
            }))
          }
        />
      );
    }
    return <Fragment key={this.state.attempt}>{this.props.children}</Fragment>;
  }
}
