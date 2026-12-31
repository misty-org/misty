import { Surface, Text } from "@misty-ui/desktop";
import { Component, type ReactNode } from "react";

type BoundaryState = { failed: boolean; detail: string };

export class AppErrorBoundary extends Component<{ children: ReactNode }, BoundaryState> {
  state: BoundaryState = { failed: false, detail: "" };
  static getDerivedStateFromError(error: unknown): BoundaryState {
    return { failed: true, detail: error instanceof Error ? error.message : String(error) };
  }
  componentDidCatch(error: unknown) {
    console.error("Misty crashed while rendering:", error);
  }
  render() {
    return this.state.failed ? (
      <Surface
        as="main"
        tone="page"
        role="alert"
        className="flex min-h-dvh flex-col items-center justify-center gap-3 p-8"
      >
        <Text bare tone="default">
          Misty encountered an unexpected error. Please restart the app.
        </Text>
        {this.state.detail ? (
          <Text bare wrap tone="muted" size="meta" className="max-w-sm text-center">
            {this.state.detail}
          </Text>
        ) : null}
      </Surface>
    ) : (
      this.props.children
    );
  }
}
