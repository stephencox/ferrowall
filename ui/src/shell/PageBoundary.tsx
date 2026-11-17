// A page that fails shows its error in place of the page; the menu and header stay.
import Alert from "@mui/material/Alert";
import { Component, type ReactNode } from "react";

interface State {
  error: Error | null;
}

export class PageBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: unknown): State {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  render() {
    if (this.state.error) {
      return <Alert severity="error">{this.state.error.message}</Alert>;
    }
    return this.props.children;
  }
}
