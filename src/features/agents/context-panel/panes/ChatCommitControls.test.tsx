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
