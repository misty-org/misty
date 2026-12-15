import { expect, it, vi } from "vitest";
import { hubAutomation, workflowTemplates } from "./hub_automation";
const request = vi.hoisted(() => vi.fn());
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: request }));
it("targets an authorized computer and submits the exact workflow step", async () => {
  await hubAutomation.start("space", "channel", "mac", workflowTemplates[0]!);
  expect(request).toHaveBeenLastCalledWith(
    "/spaces/space/workflows/runs",
    expect.objectContaining({ method: "POST" }),
  );
  expect(JSON.parse(request.mock.calls.at(-1)![1].body)).toMatchObject({
    channel_id: "channel",
    target_device_id: "mac",
    steps: [{ name: "Prepare review summary" }, { needs_review: true }],
  });
  await hubAutomation.decide("space", "id", "step-2", false);
  expect(request).toHaveBeenLastCalledWith("/spaces/space/workflows/runs/id/approve", {
    method: "POST",
    body: JSON.stringify({ approved: false, step_id: "step-2" }),
  });
});
it("keeps schedule failures visible and never resubmits server-only attributes", async () => {
  const task = {
    name: "Review",
    channel_id: "ch",
    target_device_id: "host",
    schedule: "@daily",
    message: "Review this",
    enabled: false,
  };
  request.mockRejectedValueOnce(new Error("offline"));
  await expect(
    hubAutomation.save("space", { ...task, ...{ created_by: "hidden" } }, "id", "a".repeat(64)),
  ).rejects.toThrow("offline");
  expect(JSON.parse(request.mock.calls.at(-1)![1].body)).toEqual(task);
  expect(request.mock.calls.at(-1)![1].headers).toEqual({ "If-Match": '"' + "a".repeat(64) + '"' });
});

it("never downgrades missing or malformed schedule versions to unrestricted writes", async () => {
  const count = request.mock.calls.length;
  const task = {
    name: "Review",
    channel_id: "ch",
    schedule: "@daily",
    message: "Review this",
    enabled: false,
  };
  await expect(hubAutomation.save("space", task, "id")).rejects.toThrow("Refresh schedules");
  await expect(hubAutomation.remove("space", "id", "*")).rejects.toThrow("Refresh schedules");
  await expect(hubAutomation.runNow("space", "id", "")).rejects.toThrow("Refresh schedules");
  expect(request.mock.calls).toHaveLength(count);
});
