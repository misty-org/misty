import { beforeEach, describe, expect, it, vi } from "vitest";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { noticeAgentMemoryOnce } from "./agent_memory_notice";
import type * as UiModule from "@misty/ui";

const notify = vi.hoisted(() => vi.fn());

vi.mock("@misty/ui", async (importOriginal) => ({
  ...(await importOriginal<typeof UiModule>()),
  notify,
}));

beforeEach(() => {
  useSpacesStore.setState({
    spaces: [
      { id: "personal", is_default: true },
      { id: "team", is_default: false },
    ],
  } as never);
});

describe("telling the person agents remember across Spaces", () => {
  it("says it once, the first time an agent is asked in a shared Space", async () => {
    await noticeAgentMemoryOnce("personal");
    await noticeAgentMemoryOnce("unknown");
    expect(notify).not.toHaveBeenCalled();
    await noticeAgentMemoryOnce("team");
    expect(notify).toHaveBeenCalledTimes(1);
    expect(notify.mock.calls[0][0].message).toMatch(/remember across Spaces/);
    await noticeAgentMemoryOnce("team");
    expect(notify).toHaveBeenCalledTimes(1);
  });
});
