import { cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "acct" }));

import { FolderAvatar } from "./FolderAvatars";

beforeEach(() => invoke.mockReset());
afterEach(cleanup);

describe("FolderAvatar", () => {
  it("asks for every shown folder's owner in one batch and shows their GitHub picture", async () => {
    invoke.mockResolvedValue([{ path: "/a", login: "octo cat" }]);
    const view = render(
      <>
        <FolderAvatar path="/a" size={20} />
        <FolderAvatar path="/b" />
      </>,
    );
    await waitFor(() => expect(view.container.querySelector("img")).not.toBeNull());
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("project_git_owners", {
      account: "acct",
      folders: ["/a", "/b"],
    });
    expect(view.container.querySelector("img")!.getAttribute("src")).toBe(
      "https://github.com/octo%20cat.png?size=40",
    );
    expect(view.container.querySelectorAll("img")).toHaveLength(1);
  });

  it("keeps the folder glyph when the picture fails to load", async () => {
    invoke.mockResolvedValue([{ path: "/c", login: "someone" }]);
    const view = render(<FolderAvatar path="/c" />);
    await waitFor(() => expect(view.container.querySelector("img")).not.toBeNull());
    fireEvent.error(view.container.querySelector("img")!);
    expect(view.container.querySelector("img")).toBeNull();
  });

  it("remembers owners it already knows and shows the glyph when the lookup fails", async () => {
    invoke.mockRejectedValue(new Error("no git"));
    const view = render(<FolderAvatar path="/d" />);
    await waitFor(() => expect(invoke).toHaveBeenCalledTimes(1));
    expect(view.container.querySelector("img")).toBeNull();
    invoke.mockReset();
    invoke.mockResolvedValue([]);
    view.rerender(<FolderAvatar path="/c" />);
    await new Promise((resolve) => setTimeout(resolve, 5));
    expect(invoke).not.toHaveBeenCalled();
  });
});
