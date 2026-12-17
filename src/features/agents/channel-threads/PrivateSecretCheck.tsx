// T3 Code 3230a8a3, client-runtime/secretRequest.ts. A pending local
// availability check is tied to a live run and never becomes a chat item.
import { useLayoutEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import * as z from "zod/mini";
import { SecretRequestCard, isOnePasswordAccount, isOnePasswordReference } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import {
  assertDraftOwner,
  currentDraftOwner,
} from "@/features/agents/conversations/ask/draft_records";
import { registerPrivateCheck } from "@/features/agents/runs/invocations/private_check_scope";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";
import type { AgentProfile } from "@/shared/schemas";
import { runningRunId } from "./thread_runner";
import type { ThreadPlace, AgentThreadRow } from "./thread_types";

const request = z.strictObject({
  id: z.uuidv4(),
  label: z.enum(["API_KEY", "ACCESS_TOKEN", "CLIENT_SECRET", "PASSWORD", "SIGNING_KEY"]),
});
const checked = z.strictObject({
  status: z.enum(["ready", "invalid", "unavailable", "unreadable", "timeout"]),
  proof: z.nullable(z.uuidv4()),
});
type Pending = z.infer<typeof request> & { runId: string };
type Props = {
  account: string;
  agent: AgentProfile;
  place: ThreadPlace;
  thread?: AgentThreadRow | null;
};

// Only mounted by AgentThreadConversation after privateAgentChannel checks
// the channel's audience and write access. Check ownership independently.
export function PrivateSecretCheck({ account, agent, place, thread }: Props) {
  if (
    !account ||
    !thread ||
    !agent.enabled ||
    agent.system_managed ||
    agent.id !== place.agentId ||
    agent.owner_user_id !== account ||
    agent.space_id !== place.spaceId ||
    thread.id !== place.threadId ||
    thread.space_id !== place.spaceId ||
    thread.conversation_id !== place.channelId ||
    thread.maker_user_id !== account ||
    thread.imported ||
    thread.importing ||
    !Array.isArray(thread.members) ||
    thread.members.some((id) => id !== account) ||
    (thread.run_sender_user_id && thread.run_sender_user_id !== account) ||
    (thread.lease_user_id && thread.lease_user_id !== account) ||
    isMobileApp() ||
    !hasTauriInternals()
  )
    return null;
  const owner = currentDraftOwner();
  if (owner.account !== account || owner.spaceId !== place.spaceId || !owner.profile) return null;
  const { spaceId, channelId, threadId, agentId } = place;
  const key = JSON.stringify([owner, spaceId, channelId, threadId, agentId]);
  return <Availability key={key} owner={owner} place={place} name={agent.name} />;
}

function Availability({
  owner: initialOwner,
  place,
  name,
}: {
  owner: ReturnType<typeof currentDraftOwner>;
  place: ThreadPlace;
  name: string;
}) {
  const [owner] = useState(initialOwner);
  const { account, profile } = owner;
  const { spaceId, channelId, agentId, threadId } = place;
  const [pending, setPending] = useState<Pending>();
  const live = useRef<Pending | undefined>(undefined);
  const proof = useRef<string | undefined>(undefined);
  useLayoutEffect(() => {
    let active = true;
    let revision = 0;
    try {
      assertDraftOwner(owner);
    } catch {
      return;
    }
    const unregister = registerPrivateCheck(account, { spaceId, channelId, agentId, threadId });
    const close = () => {
      active = false;
      unregister();
      proof.current = undefined;
      live.current = undefined;
      setPending(undefined);
    };
    const leaveSpace = onSpaceWindowSwitch(close);
    const leaveProfile = useProfileWindowStore.subscribe((next, prior) => {
      if (next.profile.id !== prior.profile.id || next.windowId !== prior.windowId) close();
    });
    window.addEventListener(apiSessionInvalidEvent, close);
    const refresh = async (runId?: string) => {
      if (!active || !runId || (runId !== runningRunId(threadId) && live.current?.runId !== runId))
        return;
      const serial = ++revision;
      let next: Pending | undefined;
      try {
        assertDraftOwner(owner);
        const raw = await invoke<unknown>("onepassword_review", {
          runId,
          target: { account, profile, spaceId, channelId, agentId, threadId },
          operation: { action: "read" },
        });
        assertDraftOwner(owner);
        const parsed = request.safeParse(raw);
        if (parsed.success && runningRunId(threadId) === runId) next = { ...parsed.data, runId };
      } catch {
        /* Old host, expired request or changed scope. */
      }
      if (!active || serial !== revision) return;
      if (next && live.current?.id === next.id && live.current.runId === runId) return;
      proof.current = undefined;
      live.current = next;
      setPending(next);
    };
    // Register before reading. Also handle runs that start after mount.
    const stop = getCurrentWebview().listen<string>(
      "misty://private-secret-check",
      ({ payload }) => void refresh(payload),
    );
    void stop.then(() => refresh(runningRunId(threadId))).catch(close);
    return () => {
      close();
      leaveSpace();
      leaveProfile();
      window.removeEventListener(apiSessionInvalidEvent, close);
      void stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [account, profile, owner, spaceId, channelId, agentId, threadId]);
  if (!pending || pending.runId !== runningRunId(threadId)) return null;
  const { id, runId, label } = pending;
  const guard = () => {
    assertDraftOwner(owner);
    if (live.current !== pending || runId !== runningRunId(threadId))
      throw Error("Request closed.");
  };
  const act = async (
    operation:
      | { action: "check"; reference: string | { account: string; reference: string } }
      | { action: "confirm"; proof: string }
      | { action: "decline" },
  ) => {
    guard();
    if (operation.action !== "decline") {
      // Never send a reference, category, check, or result to the Space.
      // Re-read only the same private destination's access and membership.
      const { verifyLocalAgentTarget } =
        await import("@/features/agents/conversations/ask/local_agent_draft");
      guard();
      const { ctx, agent } = await verifyLocalAgentTarget(place);
      ctx.guard();
      if (
        ctx.account !== account ||
        agent.system_managed ||
        agent.id !== agentId ||
        agent.owner_user_id !== account ||
        !agent.enabled ||
        agent.space_id !== spaceId
      )
        throw Error("Private agent unavailable.");
      guard();
    }
    const result = await invoke<unknown>("onepassword_review", {
      runId,
      target: { account, profile, spaceId, channelId, agentId, threadId },
      operation: { id, ...operation },
    });
    if (operation.action !== "check" && live.current === pending) {
      live.current = undefined;
      proof.current = undefined;
      setPending(undefined);
    }
    return result;
  };
  return (
    <SecretRequestCard
      key={id}
      label={label}
      agent={name}
      onCheck={async (reference, account) => {
        if (account && !isOnePasswordAccount(account)) return "invalid";
        if (!isOnePasswordReference(reference)) return "invalid";
        guard();
        proof.current = undefined;
        const response = checked.safeParse(
          await act({ action: "check", reference: account ? { account, reference } : reference }),
        );
        guard();
        if (!response.success) return "unavailable";
        if (response.data.status === "ready") {
          if (!response.data.proof) return "unavailable";
          proof.current = response.data.proof;
        }
        return response.data.status;
      }}
      onDecline={async () => {
        await act({ action: "decline" });
      }}
      onConfirm={async () => {
        guard();
        const token = proof.current;
        proof.current = undefined;
        if (!token) throw Error("Check again.");
        await act({ action: "confirm", proof: token });
      }}
    />
  );
}
