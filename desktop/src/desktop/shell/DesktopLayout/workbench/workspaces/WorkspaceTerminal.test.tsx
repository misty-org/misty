import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const view = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents/work_screens", () => ({
  TerminalView: (props: { id: string; focused?: boolean }) => {
    view(props.id, props.focused);
    return null;
  },
}));
vi.mock("./execution_host_terminal", () => ({
  createExecutionPeerConnector: () => undefined,
  parsePairedTarget: () => undefined,
}));
import { WorkspaceTerminal } from "./WorkspaceTerminal";
import { expectWorkspaceShell, showWorkspaceShell } from "./workspace_terminals";

afterEach(cleanup);

it("gives the keyboard to a terminal the person asked for, and only once", () => {
  const show = (id: string) => {
    const shell = { id, title: "Terminal", folder: "/work" };
    showWorkspaceShell("space", "one", shell);
    return render(
      <WorkspaceTerminal
        scope="space"
        shell={shell}
        waiting={false}
        onStart={async () => true}
        onGone={() => {}}
      />,
    );
  };
  show("opened-by-the-page").unmount();
  expect(view).toHaveBeenLastCalledWith("opened-by-the-page", false);
  expectWorkspaceShell("space", "another");
  show("elsewhere").unmount();
  expect(view).toHaveBeenLastCalledWith("elsewhere", false);
  expectWorkspaceShell("space", "one");
  show("asked").unmount();
  expect(view).toHaveBeenLastCalledWith("asked", true);
  show("asked").unmount();
  expect(view).toHaveBeenLastCalledWith("asked", false);
});
