import { beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const attachment = vi.hoisted(() => vi.fn());

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@/features/agents/conversations/composer/local_attachments", () => ({
  localAttachmentFile: attachment,
}));

import {
  browserAgentExecutionRequest,
  browserDeviceRequest,
  DeviceOperationNotAttempted,
  jobPolicyCall,
  registerRunBoundBrowserContext,
} from "./worker_browser_jobs";

type Job = Parameters<typeof browserDeviceRequest>[0];

const job = (over: Partial<Job> = {}): Job => ({
  id: "job-1",
  runId: "run-1",
  nodeId: "n",
  scopeId: "scope-1",
  operation: "browser.click",
  contextId: "ctx",
  attempt: 1,
  deadlineAt: "2026-11-30T12:00:00.000Z",
  input: { selector: "#go" },
  config: {
    agentId: "agent-1",
    taskId: "task-1",
    contextCapabilities: ["browser.click"],
    contextExpiresAt: "2026-11-30T13:00:00.000Z",
  },
  ...over,
});

const sha = async (bytes: Uint8Array<ArrayBuffer>) =>
  Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");

beforeEach(() => {
  invoke.mockReset();
  attachment.mockReset();
});

it("reads a policy call only when it is text", () => {
  expect(jobPolicyCall({ policyCall: "c-1" })).toBe("c-1");
  expect(jobPolicyCall({ policyCall: 3 })).toBeUndefined();
  expect(jobPolicyCall(null)).toBeUndefined();
});

it("builds the request with the task named, and refuses a job with no agent or context", () => {
  expect(browserAgentExecutionRequest(job())).toMatchObject({
    scopeId: "scope-1",
    grantId: "ctx:job-1",
    agentId: "agent-1",
    input: { selector: "#go", __mistyTaskId: "task-1" },
  });
  expect(() => browserAgentExecutionRequest(job({ operation: "files.read" }))).toThrow(
    "invalid_browser_grant",
  );
  expect(() => browserAgentExecutionRequest(job({ config: {} }))).toThrow("invalid_browser_grant");
  expect(browserAgentExecutionRequest(job({ input: "x", config: { agentId: "a" } })).input).toEqual(
    {
      __mistyTaskId: undefined,
    },
  );
});

it("registers a grant for the browser that ends at the earlier of its deadlines", async () => {
  invoke.mockImplementation(async (command: string) =>
    command === "browser_runtime_for_scope" ? "runtime-1" : undefined,
  );
  await registerRunBoundBrowserContext(job());
  expect(invoke).toHaveBeenCalledWith("browser_agent_grant_register", {
    request: {
      id: "runtime-1",
      scopeId: "scope-1",
      grantId: "ctx:job-1",
      agentId: "agent-1",
      capabilities: ["browser.click"],
      expiresAt: "2026-11-30T12:00:00.000Z",
    },
  });
});

it("refuses a grant the context doesn't allow, and one whose browser has closed", async () => {
  await expect(registerRunBoundBrowserContext(job({ operation: "browser.type" }))).rejects.toThrow(
    "invalid_browser_grant",
  );
  await expect(registerRunBoundBrowserContext(job({ config: "x" }))).rejects.toThrow(
    "invalid_browser_grant",
  );
  invoke.mockRejectedValue(new Error("gone"));
  await expect(registerRunBoundBrowserContext(job())).rejects.toThrow("browser_context_closed");
});

it("passes any job but an upload through as it is", async () => {
  expect(await browserDeviceRequest(job())).toMatchObject({ operation: "browser.click" });
});

it("sends a download from another tab only when the task names that download", async () => {
  const upload = (input: unknown, config: Record<string, unknown>) =>
    job({ operation: "browser.upload", input, config: { agentId: "a", ...config } });
  const source = { downloadId: "d1", sourceScopeId: "s1" };
  await expect(
    browserDeviceRequest(
      upload({ downloadId: "d1", sourceScopeId: "s1" }, { taskId: "t", downloadUpload: source }),
    ),
  ).resolves.toMatchObject({ operation: "browser.upload" });
  await expect(
    browserDeviceRequest(
      upload({ downloadId: "d2", sourceScopeId: "s1" }, { taskId: "t", downloadUpload: source }),
    ),
  ).rejects.toThrow("invalid_task_download");
  await expect(
    browserDeviceRequest(
      upload({ downloadId: "d1", sourceScopeId: "s1" }, { downloadUpload: source }),
    ),
  ).rejects.toBeInstanceOf(DeviceOperationNotAttempted);
});

it("uploads a chat attachment only while its bytes are the ones the task named", async () => {
  const bytes = new TextEncoder().encode("hello file");
  const file = {
    id: "att-1",
    name: "a.txt",
    mimeType: "text/plain",
    byteSize: bytes.length,
    sha256: await sha(bytes),
  };
  attachment.mockResolvedValue(new Blob([bytes]));
  const upload = (config: Record<string, unknown>, input: unknown = { attachmentId: "att-1" }) =>
    job({ operation: "browser.upload", input, config: { agentId: "a", ...config } });
  const request = await browserDeviceRequest(upload({ upload: file }));
  expect(request.input).toMatchObject({ file: { ...file, base64: btoa("hello file") } });
  await expect(browserDeviceRequest(upload({ upload: { ...file, sha256: "0" } }))).rejects.toThrow(
    "task_file_changed",
  );
  await expect(
    browserDeviceRequest(upload({ upload: file }, { attachmentId: "other" })),
  ).rejects.toThrow("invalid_task_file");
  await expect(
    browserDeviceRequest(upload({ upload: { ...file, byteSize: 11 * 1024 * 1024 } })),
  ).rejects.toThrow("invalid_task_file");
});

it("refuses a working file that is missing, can't be read or is too big", async () => {
  const working = (path: string) =>
    job({
      operation: "browser.upload",
      input: { path },
      config: { agentId: "a", workingFile: { runId: "run-1", path } },
    });
  invoke.mockResolvedValueOnce([]);
  await expect(browserDeviceRequest(working("out.pdf"))).rejects.toThrow("invalid_task_file");
  invoke.mockRejectedValueOnce(new Error("no"));
  await expect(browserDeviceRequest(working("out.pdf"))).rejects.toThrow("invalid_task_file");
  invoke.mockResolvedValueOnce([{ name: "data.bin", data: btoa("x") }]);
  const done = await browserDeviceRequest(working("data.bin"));
  expect(done.input).toMatchObject({ file: { mimeType: "application/octet-stream", byteSize: 1 } });
  expect(done.input).not.toHaveProperty("path");
});
