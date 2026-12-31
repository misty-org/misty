import { useMemo } from "react";
import { useShallow } from "zustand/react/shallow";
import { askedOf } from "@/bots/botNews";
import { isOpenQuestion } from "@/bots/openQuestions";
import { useAccount } from "@/model/accountStore";
import { useBots } from "@/model/botStore";
import { useDeviceTrust } from "@/model/deviceTrustStore";
import { useShared } from "@/model/sharedStore";
import { useSpaces } from "@/model/spaceStore";
import { isBotThread } from "@/model/store";
import { stateOf } from "@/model/turnReading";
import { useShownConversations } from "@/model/workspaceStore";

/** Shared workspaces the person was asked to take over, in every Space that was read. */
export function useTransfers() {
  const bySpace = useShared((state) => state.transfersBySpace);
  return useMemo(() => Object.values(bySpace).flatMap((items) => (items ?? []).filter((item) => item.status === "pending" && item.can_accept)), [bySpace]);
}

/** The person's own chats whose agent waits for an answer. What Bots ask comes with the Bots. */
export function useWaitingChats() {
  const all = useShownConversations();
  return useMemo(() => all.filter((item) => !isBotThread(item) && stateOf(item) === "waiting"), [all]);
}

/** How many things in the Inbox wait for the person. */
export function useInboxCount(): number {
  const chats = useWaitingChats().length;
  const bots = useBots((state) => askedOf(state.waiting, state.questions).filter((question) => isOpenQuestion(question, Date.now())).length + state.waiting.filter((item) => item.kind === "finished" || item.kind === "failed").length);
  const devices = useDeviceTrust((state) => state.confirmations.filter((item) => item.state === "pending").length);
  const twoFactor = useAccount((state) => state.account?.twoFactor);
  const invited = useSpaces((state) => state.invitations.length + (twoFactor ? 0 : state.closed.length));
  const workspaces = useShared(useShallow((state) => state.incomingInvites.filter((item) => item.status === "pending"))).length;
  return chats + bots + devices + invited + workspaces + useTransfers().length;
}

/** What agents are doing now, and what they finished in the last day, newest first. */
export function useActivity(now: number) {
  const all = useShownConversations();
  return useMemo(() => {
    const newest = [...all].sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    return {
      working: newest.filter((item) => stateOf(item) === "working"),
      ended: newest.filter((item) => !isBotThread(item) && ["done", "failed"].includes(stateOf(item)) && now - Date.parse(item.updated_at) < 86_400_000).slice(0, 12),
    };
  }, [all, now]);
}
