import { aiSurfaceAPI, subscribeToAiInvocation } from "./runs/invocations/api";
import { localAttachmentImage } from "./conversations/composer/local_attachments";
import { configureAgentsRuntime } from "./agents_runtime";
export function initializeHostAgentsRuntime() {
  configureAgentsRuntime({
    aiSurfaceAPI,
    subscribeToAiInvocation,
    readImage: localAttachmentImage,
  });
}
