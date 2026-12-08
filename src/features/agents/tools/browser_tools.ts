import { localAttachmentFile } from "@/features/agents/conversations/composer/local_attachments";
import {
  argumentsInvalid,
  browserToolFailure,
  deviceFailureMessage,
  invalidRequest,
  notAllowed,
  observationFailed,
} from "./device_failures";
import { browserToolConfig, buildDeviceJob, settleDeviceJob } from "./device_job";
import { appPageOfScope } from "@/features/agents/tabs/app_page_scopes";
import { addressWithoutHost } from "./address_check";
import { extractionReply } from "./extract_links";
import { LocalToolRejected, type LocalToolRequest } from "./host";
import {
  adoptChatTab,
  browserScopeAllowed,
  browserToolSurface,
  contextFor,
  scopeTaskId,
  type RunEntry,
} from "./run_contexts";
import { joinAppPage } from "./app_page_join";

const screenAct = "browser.act";
const schemaLimit = 16 << 10;

function checkExtractRequest(input: Record<string, unknown>) {
  const instruction = input.instruction;
  if (typeof instruction !== "string" || !instruction.trim() || instruction.length > 4000) {
    throw invalidRequest("browser_extract needs an instruction");
  }
  const schema = input.schema as { type?: unknown } | undefined;
  if (!schema || JSON.stringify(schema).length > schemaLimit || schema.type !== "object") {
    throw invalidRequest("browser_extract needs a JSON Schema whose top level has type object");
  }
}

async function attachmentDetails(file: { id: string; name: string }) {
  try {
    const blob = await localAttachmentFile(file.id);
    const digest = await crypto.subtle.digest("SHA-256", await blob.arrayBuffer());
    const sha256 = Array.from(new Uint8Array(digest), (byte) =>
      byte.toString(16).padStart(2, "0"),
    ).join("");
    return { ...file, mimeType: blob.type, byteSize: blob.size, sha256 };
  } catch {
    throw new LocalToolRejected(
      "invalid_task_file",
      deviceFailureMessage("device_execution_failed"),
    );
  }
}

async function uploadConfig(entry: RunEntry, input: Record<string, unknown>, runId: string) {
  const target = [input.elementRef, input.ref].filter(Boolean);
  if (target.length !== 1) throw argumentsInvalid();
  const { attachmentId, downloadId, sourceScopeId, path } = input as Record<
    string,
    string | undefined
  >;
  if (path !== undefined) {
    if (attachmentId || downloadId || sourceScopeId || !path.trim()) throw argumentsInvalid();
    return { workingFile: { runId, path } };
  }
  if (downloadId && sourceScopeId && !attachmentId) {
    if (!entry.agentId || !entry.taskId || !browserScopeAllowed(entry, sourceScopeId)) {
      throw notAllowed();
    }
    return { downloadUpload: { downloadId, sourceScopeId } };
  }
  if (!attachmentId || downloadId || sourceScopeId) throw argumentsInvalid();
  const file = entry.attachments.find((item) => item.id === attachmentId);
  if (!file) throw notAllowed();
  return { upload: await attachmentDetails(file) };
}

export async function runBrowserTool(request: LocalToolRequest, started: RunEntry) {
  const name = request.name;
  const scopeId = typeof request.input.scopeId === "string" ? request.input.scopeId : "";
  if (scopeId.length < 8) throw argumentsInvalid();
  let entry = started;
  const appPage = appPageOfScope(scopeId);
  if (!browserScopeAllowed(entry, scopeId)) {
    const adopted = appPage
      ? await joinAppPage(request, entry, scopeId)
      : await adoptChatTab(entry, scopeId);
    if (!adopted || !browserScopeAllowed(adopted, scopeId)) throw notAllowed();
    entry = adopted;
  }
  if (appPage) await appPage.beforeCall(request.runId);
  const context = contextFor(entry, scopeId, name);
  if (!context) throw new LocalToolRejected("invalid_scope", deviceFailureMessage("invalid_scope"));
  const surface = browserToolSurface(entry, scopeId);
  if (name.startsWith("browser.workspace.") || (name === screenAct && surface !== "browser")) {
    if (
      entry.executionMode !== "agent" ||
      entry.windowLabel !== "main" ||
      !entry.taskId ||
      surface === "browser"
    ) {
      throw notAllowed();
    }
  }
  const config: Record<string, unknown> = {
    ...browserToolConfig(entry, request.policyCall),
    taskId: scopeTaskId(entry, scopeId),
    ...(name === screenAct ? { surface } : {}),
    ...(name === "browser.upload" ? await uploadConfig(entry, request.input, request.runId) : {}),
  };
  if (name === "browser.extract") checkExtractRequest(request.input);
  if (name === "browser.navigate") await addressWithoutHost(String(request.input.url ?? ""));
  const input = request.input;
  const outcome = await settleDeviceJob(
    buildDeviceJob({
      entry,
      context,
      callId: request.callId,
      node: "browser_tool",
      operation: name,
      input,
      config,
    }),
    request.signal,
  );
  if (!outcome.ok) throw browserToolFailure(name, outcome.error, outcome.stopped);
  if (name !== "browser.extract") return outcome.output;
  const reply = extractionReply(outcome.output);
  if (!reply) throw observationFailed();
  return reply;
}
