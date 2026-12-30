import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { deferred } from "@/tests/deferred";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { ProjectDiffsView } from "./ProjectDiffsView";
import type { SpaceTeam } from "@misty/work/tasks/task_types";

const api = vi.hoisted(() => ({
  account: "local",
  profile: "p1",
  windowId: "window-1",
  space: "personal-key",
  generation: 3,
  ready: true,
  referenceOnly: false,
  owner: "local",
  folder: "/approved/work",
  invoke: vi.fn(),
  open: vi.fn(),
  status: vi.fn(),
  host: vi.fn(),
  publish: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: api.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: api.open }));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({ MistyMarkdown: () => null }));
vi.mock("./SourceDraftAction", () => ({ SourceDraftAction: () => null }));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewFocused: () => true,
  currentProfile: () => ({ id: api.profile }),
  currentWindowId: () => api.windowId,
  useProfileWindowStore: (read: (state: unknown) => unknown) =>
    read({ profile: { id: api.profile }, windowId: api.windowId }),
  spaceWindow: () => ({ spaceId: api.space }),
  onSpaceWindowSwitch: () => () => {},
}));
vi.mock("@/features/spaces/core", () => {
  const getState = () => ({
    snapshotReady: api.ready,
    referenceOnly: api.referenceOnly,
    spaces: [{ id: "personal-key", owner_user_id: api.owner }],
  });
  return {
    useSpacesStore: Object.assign((read: (state: unknown) => unknown) => read(getState()), {
      getState,
    }),
  };
});
vi.mock("./project_repository_store", async (load) => {
  const getState = () => ({
    generation: 1,
    owns: () => true,
    byProjectId: { team: api.folder },
  });
  return {
    ...(await load<object>()),
    useProjectRepositoryStore: Object.assign(
      (read: (state: unknown) => unknown) => read(getState()),
      { getState },
    ),
  };
});
vi.mock("@/api/client/session", async (load) => ({
  ...(await load<object>()),
  readAPIAccountId: () => api.account,
  readAPISessionGeneration: () => api.generation,
  isAPISessionTransitioning: () => false,
  isAPISignedOut: () => false,
}));

const owner = {
  account: "local",
  profile: "p1",
  windowId: "window-1",
  spaceId: "personal-key",
  folder: "/approved/work",
};
const view = (team = false, folder = owner.folder) => (
  <ProjectDiffsView
    workspaceReview={!team}
    checkout={folder}
    workspaceAccount={owner.account}
    spaceId={owner.spaceId}
    defaultBranch="main"
    webUrl={null}
    repoLabel="work"
    trackerProject={
      team
        ? ({
            id: "team",
            space_id: owner.spaceId,
            owner_user_id: owner.account,
            revision: 1,
          } as SpaceTeam)
        : undefined
    }
  />
);
const status = { hasRemotes: false, branch: "main", unstaged: [], staged: [], untracked: [] };
const host = {
  provider: "github",
  host: "github.com",
  viewer: "alice",
  branch: "main",
  head: "a".repeat(40),
};
const url = "https://github.com/alice/demo";
const receipt = {
  url,
  remoteUrl: url + ".git",
  remoteName: "origin",
  branch: "main",
  status: "pushed",
};
const button = (name: string) => screen.findByRole("button", { name });
const click = async (name: string) => fireEvent.click(await button(name));
const enter = async (label: string, value: string) =>
  fireEvent.change(await screen.findByLabelText(label), { target: { value } });
const start = async (team = false) => {
  const surface = render(view(team));
  await click("Publish");
  expect(api.host).not.toHaveBeenCalled();
  return surface;
};
const review = async (team = false) => {
  const surface = await start(team);
  await click("Check account");
  await enter("Repository name", "demo");
  await click("Review");
  return surface;
};

beforeAll(async () => {
  await import("./PublishToolbar");
});

beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(api, {
    account: "local",
    profile: "p1",
    windowId: "window-1",
    space: "personal-key",
    generation: 3,
    ready: true,
    referenceOnly: false,
    owner: "local",
    folder: owner.folder,
  });
  api.status.mockResolvedValue(status);
  api.host.mockResolvedValue(host);
  api.publish.mockResolvedValue(receipt);
  api.invoke.mockImplementation(async (cmd: string, args: unknown) => {
    switch (cmd) {
      case "repo_git_status":
        return api.status(args);
      case "repo_git_working_diff":
        return { files: [] };
      case "repo_publish_host":
        return api.host(args);
      case "repo_publish_repository":
        return api.publish(args);
      default:
        throw Error("unexpected command " + cmd);
    }
  });
});
afterEach(cleanup);

it("publishes only after reviewing the exact signed-in namespace, checkout, branch, visibility, URL and history", async () => {
  await review();
  expect(api.host).toHaveBeenCalledExactlyOnceWith({ ...owner, provider: "github" });
  expect(
    screen.getByText(/private repository at https:\/\/github.com\/alice\/demo as @alice/),
  ).toBeTruthy();
  expect(screen.getByText(/origin to \/approved\/work/)).toBeTruthy();
  expect(screen.getByText(/main at a{40} with its full committed history/)).toBeTruthy();
  expect(api.publish).not.toHaveBeenCalled();
  const submit = await button("Publish");
  fireEvent.click(submit);
  fireEvent.click(submit);
  await screen.findByText(/Published main/);
  expect(api.host).toHaveBeenCalledTimes(2);
  expect(api.publish).toHaveBeenCalledExactlyOnceWith({
    ...owner,
    expected: host,
    name: "demo",
    remoteName: "origin",
    protocol: "https",
    visibility: "private",
  });
  expect(api.open).not.toHaveBeenCalled();
  await click("Open repository");
  expect(api.open).toHaveBeenCalledExactlyOnceWith(url);
  await click("Done");
  await waitFor(() => expect(api.status).toHaveBeenCalledTimes(2));
});

it("supports an empty GitLab team with SSH and requires fresh public consent after editing", async () => {
  const expected = { ...host, provider: "gitlab", host: "gitlab.com", head: null };
  api.host.mockResolvedValue(expected);
  api.publish.mockResolvedValue({
    ...receipt,
    url: "https://gitlab.com/alice/demo",
    remoteUrl: "git@gitlab.com:alice/demo.git",
    remoteName: "publish",
    status: "remote_added",
  });
  await start(true);
  fireEvent.click(screen.getByRole("radio", { name: "GitLab" }));
  await click("Check account");
  await enter("Repository name", "demo");
  await enter("Remote name", "publish");
  fireEvent.click(screen.getByRole("radio", { name: "Public" }));
  fireEvent.click(screen.getByRole("radio", { name: "SSH" }));
  await click("Review");
  expect(await button("Publish")).toHaveProperty("disabled", true);
  expect(screen.getByText(/git@gitlab.com:alice\/demo.git/)).toBeTruthy();
  expect(screen.getByText(/empty repository and add the remote without pushing/)).toBeTruthy();
  fireEvent.click(screen.getByRole("checkbox"));
  await click("Back");
  await click("Review");
  expect(await button("Publish")).toHaveProperty("disabled", true);
  fireEvent.click(screen.getByRole("checkbox"));
  await click("Publish");
  await screen.findByText(/Created an empty repository and added publish/);
  expect(api.publish).toHaveBeenCalledExactlyOnceWith({
    ...owner,
    expected,
    name: "demo",
    remoteName: "publish",
    protocol: "ssh",
    visibility: "public",
  });
});

it.each(["created", "remote_added", "unconfirmed", "unknown"])(
  "never repeats a partial or uncertain %s outcome",
  async (value) => {
    if (value === "unknown") api.publish.mockRejectedValue(Error("unsafe CLI output"));
    else api.publish.mockResolvedValue({ ...receipt, status: value });
    await review();
    await click("Publish");
    await button("Done");
    expect(
      screen.getByText(
        value === "created"
          ? /couldn’t add origin/
          : value === "remote_added"
            ? /push was not confirmed/
            : /couldn’t confirm publication/,
      ),
    ).toBeTruthy();
    expect(screen.queryByText(/unsafe CLI output/)).toBeNull();
    expect(api.publish).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Publish" })).toBeNull();
  },
);

it("does not accept a second provider account, changed head, or lost checkout grant during the final read", async () => {
  for (const changed of [{ ...host, viewer: "mallory" }, { ...host, head: "b".repeat(40) }, null]) {
    const surface = await review();
    if (changed) api.host.mockResolvedValueOnce(changed);
    else api.host.mockRejectedValueOnce(Error("lost folder"));
    await click("Publish");
    await screen.findByText(/No publish request was sent/);
    expect(api.publish).not.toHaveBeenCalled();
    api.host.mockClear();
    surface.unmount();
  }
});

it("keeps the published namespace fixed, blocks bad names and retries only the account check", async () => {
  api.host.mockRejectedValueOnce(Error("token"));
  await start();
  await click("Check account");
  expect(await screen.findByRole("alert")).toBeTruthy();
  expect(screen.queryByText("token")).toBeNull();
  await click("Check again");
  for (const invalid of [
    "bad.git",
    "../slug",
    "org/repo",
    "x..y",
    "-slug",
    "name.",
    "slug\u202e",
    "x".repeat(101),
  ]) {
    await enter("Repository name", invalid);
    expect(await button("Review")).toHaveProperty("disabled", true);
  }
  await enter("Repository name", "valid");
  await enter("Remote name", "-bad");
  expect(await button("Review")).toHaveProperty("disabled", true);
  expect(api.publish).not.toHaveBeenCalled();
});

it.each(["account", "profile", "windowId", "space", "generation", "folder", "owner"] as const)(
  "invalidates a pending publication on %s change",
  async (key) => {
    await review(true);
    const late = deferred<typeof host>();
    api.host.mockReturnValueOnce(late.promise);
    await click("Publish");
    if (key === "generation") api.generation++;
    else api[key] = "changed";
    await act(async () => late.resolve(host));
    expect(api.publish).not.toHaveBeenCalled();
    act(() => {
      window.dispatchEvent(new Event(apiSessionInvalidEvent));
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  },
);

it("does not carry account discovery into a different checkout", async () => {
  const late = deferred<typeof host>();
  api.host.mockReturnValueOnce(late.promise);
  const surface = await start();
  await click("Check account");
  surface.rerender(view(false, "/other"));
  await act(async () => late.resolve(host));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.publish).not.toHaveBeenCalled();
});

it("requires explicit no-remotes and a live Space the person is in", async () => {
  for (const overrides of [
    { referenceOnly: true },
    { ready: false },
    { space: "none" },
    { hasRemotes: true },
    { hasRemotes: undefined },
  ]) {
    Object.assign(
      api,
      { owner: "local", ready: true, referenceOnly: false, space: owner.spaceId },
      overrides,
    );
    api.status.mockResolvedValue({ ...status, ...overrides });
    const surface = render(view());
    await screen.findByText("Working tree is clean.");
    expect(screen.queryByRole("button", { name: "Publish" })).toBeNull();
    expect(api.host).not.toHaveBeenCalled();
    surface.unmount();
  }
});

it("publishes a person's own folder in a Space someone else owns, but not a team's", async () => {
  api.owner = "other";
  api.status.mockResolvedValue(status);
  const own = render(view());
  expect(await button("Publish")).toBeTruthy();
  own.unmount();
  render(view(true));
  await screen.findByText("Working tree is clean.");
  expect(screen.queryByRole("button", { name: "Publish" })).toBeNull();
});
