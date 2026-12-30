import { localAttachmentImage } from "./conversations/composer/local_attachments";
import { configureAgentsRuntime } from "./agents_runtime";
export function initializeHostAgentsRuntime() {
  configureAgentsRuntime({ readImage: localAttachmentImage });
}
