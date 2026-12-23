import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { ProjectRepositorySurface } from "./ProjectRepositorySurface";
import type { SpaceProject } from "@misty/work/tasks/task_types";

const open = vi.hoisted(() => vi.fn());
vi.mock("./project_ports", () => ({ projectRepositoryPort: { maybe: () => undefined } }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: open }));

afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

function show(url: string, surface: "issues" | "commits" | "diffs" | "prs" = "prs") {
  const settings = vi.fn();
  const project = { id: "p", name: "Project", repository_url: url } as SpaceProject;
  render(
    <ProjectRepositorySurface
      project={project}
      spaceId="space"
      surface={surface}
      onOpenSettings={settings}
    />,
  );
  return settings;
}

it.each([
  ["git@github.com:user/repo.git", "prs", "https://github.com/user/repo/pulls"],
  ["https://github.com/user/repo/", "diffs", "https://github.com/user/repo/compare"],
  ["https://gitlab.com/group/repo.git", "prs", "https://gitlab.com/group/repo/-/merge_requests"],
  [
    "https://gitlab.example.org/group/repo/",
    "issues",
    "https://gitlab.example.org/group/repo/-/issues",
  ],
  ["https://code.example.org/group/repo", "commits", "https://code.example.org/group/repo"],
] as const)("opens the expected %s view only when requested", (url, surface, result) => {
  open.mockResolvedValue(undefined);
  show(url, surface);
  expect(open).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Open in browser" }));
  expect(open).toHaveBeenCalledExactlyOnceWith(result);
});

it.each(["", "file:///etc/temp", "https://guest:secret@github.com/me/repo", "javascript:alert(1)"])(
  "offers settings instead of launching an invalid repository link",
  (url) => {
    const settings = show(url);
    expect(screen.queryByRole("button", { name: "Open in browser" })).toBeNull();
    expect(screen.queryByText(/secret/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Project settings" }));
    expect(settings).toHaveBeenCalledOnce();
    expect(open).not.toHaveBeenCalled();
  },
);
