import "@/setup/settingsSections";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { configureAPISession } from "@/api/client/session";
import {
  beginRequestTrace,
  followRequestTraces,
  requestTraceSnapshot,
  type RequestTrace,
} from "@/api/client/requestTraces";
import { newClientRequestID } from "@/shared/platform/requestCorrelation";
import { settingsPage } from "@/features/settings/SettingsRegistry";
import { searchSettings } from "@/features/settings";
import { DiagnosticsSection } from "./DiagnosticsSection";
import { traceDiagnostics } from "./traceDiagnostics";

const host = vi.hoisted(() => ({ invoke: vi.fn(), account: "a", profile: "p", spaceId: "s" }));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useProfileWindowStore: () => host.profile,
  useSpaceWindowStore: () => host.spaceId,
}));
vi.mock("@/shared/lib/signedInAccount", () => ({ useSignedInUserId: () => host.account }));

let observer: ReturnType<typeof followRequestTraces>;
const sample = { cpuCount: 8, cpuPercent: 12.5, memoryUsed: 4e9, memoryTotal: 8e9 };
/** What one sample asks the computer. */
const sampled = [["project_host_resources"], ["project_host_processes"]];
const path = "/spaces/s/tasks/private?query=secret";
const trace = (outcome: RequestTrace["outcome"]) => {
  const id = newClientRequestID();
  beginRequestTrace(path, "GET", id)!(outcome);
  return id;
};
beforeEach(() => {
  configureAPISession({
    isTransitioning: () => false,
    readAccountId: () => host.account,
    readGeneration: () => 1,
    readToken: async () => null,
  });
  observer = followRequestTraces(() => host);
  host.invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "project_host_resources" ? sample : [],
    );
});
afterEach(() => {
  cleanup();
  observer.stop();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

it("is under the Hub's Health and can be searched for", () => {
  expect(settingsPage("diagnostics")?.area).toBe("health");
  for (const keyword of ["trace ID", "latency", "memory", "crash log"])
    expect(searchSettings(keyword).some((result) => result.page === "diagnostics")).toBe(true);
});

it("shows failure grouping, latency ranking, counts and interruption exclusion", () => {
  const span = (
    id: string,
    endedAt: number,
    durationMs: number,
    outcome: RequestTrace["outcome"],
    name = "GET Tasks",
  ): RequestTrace => ({
    name,
    traceId: id,
    endedAt,
    durationMs,
    outcome,
  });
  const data = traceDiagnostics([
    span("b", 2, 1100, 403),
    span("a", 1, 1000, 403),
    span("c", 3, 4000, "Canceled"),
    span("d", 4, 800, "Invalid response", "GET Library"),
  ]);
  expect(data.failureCount).toBe(3);
  expect(data.slowSpanCount).toBe(2);
  expect(data.interruptionCount).toBe(1);
  expect(data.parseErrorCount).toBe(1);
  expect(data.latestFailures.map((row) => row.traceId)).toEqual(["d", "b", "a"]);
  expect(data.slowestSpans.map((row) => row.traceId)).toEqual(["b", "a", "d"]);
  expect(data.commonFailures[0]).toMatchObject({ count: 2, latest: { traceId: "b" } });
  expect(data.topSpansByCount[0]).toMatchObject({
    count: 3,
    totalDurationMs: 6100,
    failureCount: 2,
    maxDurationMs: 4000,
  });
});

it("filters, inspects and copies only the generated ID, clears history and keeps crash-log reveal explicit", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  const original = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  try {
    const id = trace(403);
    trace(204);
    render(<DiagnosticsSection />);
    await screen.findByText("12.5%");
    expect(host.invoke.mock.calls).toEqual(sampled);
    expect(screen.getByText("50.0%")).toBeTruthy();
    expect(screen.queryByText(/secret|private/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Request traces" }));
    const filter = screen.getByLabelText("Filter requests");
    fireEvent.change(filter, { target: { value: "403" } });
    const table = within(screen.getByRole("table", { name: "Request details" }));
    expect(table.getByText("HTTP 403")).toBeTruthy();
    expect(table.queryByText("HTTP 204")).toBeNull();
    expect(writeText).not.toHaveBeenCalled();
    fireEvent.click(table.getByRole("button", { name: "Copy trace ID" }));
    await waitFor(() => expect(writeText.mock.calls).toEqual([[id]]));
    fireEvent.click(screen.getByRole("button", { name: "Clear traces" }));
    expect(requestTraceSnapshot()).toEqual([]);
    expect(screen.queryByText(id)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Reveal log file" }));
    expect(host.invoke.mock.calls).toEqual([...sampled, ["app_reveal_crash_log"]]);
  } finally {
    if (original) Object.defineProperty(navigator, "clipboard", original);
    else Reflect.deleteProperty(navigator, "clipboard");
  }
});

it("rejects invalid samples, permits manual retry and stops sampling on unmount", async () => {
  vi.useFakeTimers();
  host.invoke.mockResolvedValueOnce({ ...sample, memoryTotal: 0 });
  const { unmount } = render(<DiagnosticsSection />);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1);
  });
  expect(screen.getByText("Resource usage is unavailable.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Refresh resource history" }));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5_000);
  });
  expect(screen.getByText("Resource sample history (2 samples)")).toBeTruthy();
  expect(host.invoke).toHaveBeenCalledTimes(3 * sampled.length);
  unmount();
  await vi.advanceTimersByTimeAsync(15_000);
  expect(host.invoke).toHaveBeenCalledTimes(3 * sampled.length);
});
