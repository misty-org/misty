import { useMistyDomainTools } from "./use_misty_domain_tools";

/** Serves Misty's own tools to agents. It loads after the window draws, since it brings the editors' code. */
export function SpaceToolHost({ spaceId }: { spaceId: string | undefined }) {
  useMistyDomainTools(spaceId);
  return null;
}
