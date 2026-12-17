// Adapt Orca 298e0587 NativeChatInlineVisual's explicit preview handoff.
// Resolve an existing, versioned Library link. Never publish or open a local path.
import { useLayoutEffect, useRef } from "react";
import { notify } from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { agentAccountId, useAgentAccountId } from "@/features/agents/personal/agent_account";
import { spaceWindow, useSpaceWindowStore } from "@/features/app-windows";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { chatActivityAPI, type ChatOutput } from "./chat_activity_api";

export function useSavedOutput(conversation: string, space: string | undefined) {
  const account = useAgentAccountId();
  const current = useSpaceWindowStore((state) => state.identity.spaceId);
  const generation = readAPISessionGeneration();
  const pending = useRef<symbol | null>(null);
  const scope = JSON.stringify([conversation, space, current, account, generation]);
  const live = useRef<string | null>(null);
  useLayoutEffect(() => {
    live.current = scope;
    return () => {
      live.current = null;
      pending.current = null;
    };
  }, [scope]);

  return ({ artifact, version, path }: ChatOutput) => {
    if (
      !conversation ||
      !account ||
      !space ||
      space !== current ||
      !artifact ||
      !version ||
      version < 1 ||
      !Number.isSafeInteger(version)
    )
      return;
    return async () => {
      if (live.current !== scope) return;
      const token = Symbol();
      pending.current = token;
      const valid = () =>
        pending.current === token &&
        account === agentAccountId() &&
        generation === readAPISessionGeneration() &&
        spaceWindow().spaceId === space &&
        !document.hidden;
      if (!valid()) return;
      try {
        const rows = await chatActivityAPI.outputs(conversation);
        if (!valid()) return;
        const matches = rows.filter((item) => item.path === path);
        if (
          matches.length === 1 &&
          matches[0]?.artifact === artifact &&
          matches[0].version === version
        ) {
          const query = new URLSearchParams({ artifact, version: String(version) });
          requestOpenRoute("/spaces/" + encodeURIComponent(space) + "/artifacts?" + query, true);
          return;
        }
      } catch {
        // The native message may contain a local path.
      }
      if (valid()) notify({ tone: "error", message: "This saved version is no longer available." });
    };
  };
}
