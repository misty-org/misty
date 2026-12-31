import { localAttachmentImage } from "./conversations/composer/localAttachments";
import { configureAgentsRuntime } from "./agentsRuntime";
export function initializeHostAgentsRuntime() {
  configureAgentsRuntime({ readImage: localAttachmentImage });
}
