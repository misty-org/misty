import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, it, expect, vi } from "vitest";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { ChatCommitControls } from "./ChatCommitControls";
const api = vi.hoisted(() => ({ commitAndPush: vi.fn(), push: vi.fn() }));
vi.mock("@/features/agents/context-panel/repository_forge_api", () => ({
  repositoryForgeAPI: api,
}));
afterEach(cleanup);

it("keeps the T3 commit policy and refreshes only matching Workbench views", async () => {
  const changed = vi.fn();
  const another = vi.fn();
  function Listener() {
    useCheckoutUpdates("/mine", changed);
    useCheckoutUpdates("/theirs", another);
    return null;
  }
  api.commitAndPush.mockRejectedValueOnce({ pushError: "Offline" });
  api.push.mockResolvedValueOnce("");
  render(
    <>
      <ChatCommitControls repoRoot="/mine" canWrite />
      <Listener />
    </>,
  );
  fireEvent.change(screen.getByLabelText("Commit message"), { target: { value: "My edit" } });
  fireEvent.click(screen.getByRole("button", { name: "Commit & push" }));
  await screen.findByText("Offline");
  expect(api.commitAndPush).toHaveBeenCalledExactlyOnceWith("/mine", "My edit", true);
  expect(changed).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole("button", { name: "Push branch" }));
  await waitFor(() => expect(screen.queryByText("Offline")).toBeNull());
  expect(api.commitAndPush).toHaveBeenCalledOnce();
  expect(api.push).toHaveBeenCalledExactlyOnceWith("/mine");
  expect(changed).toHaveBeenCalledTimes(2);
  expect(another).not.toHaveBeenCalled();
});

it("queues commits and runs the commit queue sequentially", async () => {
  api.commitAndPush.mockReset().mockResolvedValue("");
  render(<ChatCommitControls scope="queue-test-scope" repoRoot="/mine-q" canWrite />);

  fireEvent.change(screen.getByLabelText("Commit message"), {
    target: { value: "First queued commit" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Queue commit" }));

  expect(screen.getByText("Queued commits (1)")).toBeTruthy();
  expect(screen.getByText("First queued commit")).toBeTruthy();

  fireEvent.click(screen.getByRole("button", { name: "Run queue" }));
  await waitFor(() => expect(screen.queryByText("Queued commits (1)")).toBeNull());
  expect(api.commitAndPush).toHaveBeenCalledWith(
    "/mine-q",
    "First queued commit",
    false,
    undefined,
    undefined,
  );
});
