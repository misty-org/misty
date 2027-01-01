import type { NativeDomainHandler } from "@misty/agent-kit";
import { useMistyDomainTools } from "./useMistyDomainTools";

/** Serves Misty's own tools to agents. It loads after the window draws, since it brings the editors' code. */
export function SpaceToolHost({
  spaceId,
  buildHandler,
}: {
  spaceId: string | undefined;
  buildHandler?: NativeDomainHandler;
}) {
  useMistyDomainTools(spaceId, buildHandler);
  return null;
}
