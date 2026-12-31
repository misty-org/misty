import { parseSetupDeepLink } from "./serverAddress";
import { openSetupLink } from "./setupLinkStore";

export function openSetupDeepLink(rawUrl: string): void {
  const link = parseSetupDeepLink(rawUrl);
  if (link) openSetupLink(link);
}
