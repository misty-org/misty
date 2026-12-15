import { CircleSlash, FilePen, FileText, Plug, ShieldCheck, SquareTerminal } from "lucide-react";
import { ActivityRow, MenuItem, PaneLoading, Text, notify } from "@misty/ui";
import { useCachedResource } from "@/api/cache/cached_resource";
import { alwaysGrantsKey, reloadAlwaysGrants } from "@/features/agents/turns/always_grants";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { findThreadPlace } from "@/features/agents/channel-threads/thread_store";
import {
  listAlwaysGrants,
  removeAlwaysGrant,
  type AlwaysGrant,
} from "@/features/agents/conversations/view/engine/engine_api";
import { hasTauriInternals } from "@/shared/platform/tauri";

const kindIcons = {
  command: SquareTerminal,
  "file-change": FilePen,
  "file-read": FileText,
  "mcp-elicitation": Plug,
  permission: ShieldCheck,
} as const;

export function channelOfConversation(conversationId: string): string {
  return findThreadPlace(conversationId)?.channelId ?? "";
}

export function AlwaysGrantRows({
  conversationId,
  showEmpty,
}: {
  conversationId: string;
  showEmpty?: boolean;
}) {
  const channel = channelOfConversation(conversationId);
  const grants = useCachedResource(
    channel && hasTauriInternals() ? alwaysGrantsKey(channel) : null,
    () => listAlwaysGrants(agentAccountId(), channel),
  );
  const remove = (grant: AlwaysGrant) =>
    void removeAlwaysGrant(agentAccountId(), channel, grant).then(reloadAlwaysGrants, () =>
      notify({ message: "That approval couldn't be removed.", tone: "error" }),
    );
  if (showEmpty && (grants.loading || grants.error))
    return (
      <PaneLoading
        inline
        label="Permissions"
        error={grants.error ? "Couldn’t load permissions." : null}
        onRetry={() => void grants.reload()}
      />
    );
  if (showEmpty && !grants.data?.length)
    return (
      <Text tone="muted" wrap>
        No saved approvals for this channel.
      </Text>
    );
  return (grants.data ?? []).map((grant) => (
    <ActivityRow
      key={`${grant.engine}:${grant.kind}:${grant.rule}`}
      icon={kindIcons[grant.kind as keyof typeof kindIcons] ?? ShieldCheck}
      label={grant.rule}
      value="Always"
      menuLabel={`${grant.rule} actions`}
      menu={<MenuItem icon={CircleSlash} label="Remove" onSelect={() => remove(grant)} />}
    />
  ));
}
