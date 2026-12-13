import { useCallback, useEffect, useMemo, useState } from "react";
import { X } from "lucide-react";
import {
  EmptyState,
  ErrorState,
  IconButton,
  Input,
  LargeTitleHeader,
  ListRow,
  PaneLoading,
  SectionHeading,
  Separator,
  StackPage,
  Text,
  spaceIcons,
  useStack,
  type IconSource,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { AgentAvatar } from "@/features/agents";
import {
  SpaceAvatar,
  conversationName,
  searchSpaceText,
  spaceNavigationName,
  spacesAPI,
  useSpacesStore,
  type Space,
  type SpaceConversation,
} from "@/features/spaces";
import { excerpt, fieldScore, matchScore } from "@/features/search";
import { openMobilePlace, useMobileNavigation } from "@/mobile/shell/mobile_navigation";
import { useMobileSpaceAgents } from "@/mobile/shell/space_agents";
import { parseMobileSearch, type MobileSearchScope } from "./mobile_search_query";
import { mobileSettingEntries, openMobileSettingTarget } from "./SearchSettings";

type HitGroup = "Spaces" | "Agents" | "Channels" | "Settings" | "Tasks" | "Messages";

type Hit = {
  id: string;
  group: HitGroup;
  title: string;
  description?: string;
  detail?: string;
  leading: IconSource;
  match: number;
  at?: string;
  onOpen: () => void;
};

const groups: HitGroup[] = ["Spaces", "Agents", "Channels", "Settings", "Tasks", "Messages"];

function snippetText(text: string, query: string): string {
  return excerpt(text, query)
    .map((part) => part.text)
    .join("");
}

function useChannels(spaces: Space[], wanted: boolean) {
  const [bySpace, setBySpace] = useState<Record<string, SpaceConversation[]>>({});
  const missing = spaces.filter((space) => !bySpace[space.id]).map((space) => space.id);
  const missingKey = missing.join(",");
  useEffect(() => {
    if (!wanted || !missingKey) return;
    let live = true;
    for (const spaceId of missingKey.split(","))
      void spacesAPI
        .conversations(spaceId)
        .then((result) => {
          if (live) setBySpace((current) => ({ ...current, [spaceId]: result.conversations }));
        })
        .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [wanted, missingKey]);
  return bySpace;
}

function useSpaceAgentsForSearch(spaces: Space[], wanted: boolean) {
  const bySpace = useMobileSpaceAgents((state) => state.bySpace);
  const missing = spaces.filter((space) => !bySpace[space.id]).map((space) => space.id);
  const missingKey = missing.join(",");
  useEffect(() => {
    if (!wanted || !missingKey) return;
    const store = useMobileSpaceAgents.getState();
    for (const spaceId of missingKey.split(",")) void store.load(spaceId);
  }, [wanted, missingKey]);
  return bySpace;
}

type RemoteState = {
  key: string;
  hits: Hit[];
  waiting: number;
  error: string | null;
};

function useRemoteHits(spaces: Space[], words: string, scope: MobileSearchScope) {
  const [retryNonce, setRetryNonce] = useState(0);
  const [found, setFound] = useState<RemoteState>({
    key: "",
    hits: [],
    waiting: 0,
    error: null,
  });
  const enabled =
    words.length >= 2 &&
    spaces.length > 0 &&
    (scope === "all" || scope === "space" || scope === "messages");
  const spacesKey = spaces.map((space) => space.id).join(",");
  const includeTasks = scope !== "messages";
  const key = `${spacesKey}\n${includeTasks ? "all" : "messages"}\n${words}\n${retryNonce}`;

  useEffect(() => {
    if (!enabled) return;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      setFound({ key, hits: [], waiting: spaces.length, error: null });
      for (const space of spaces)
        void searchSpaceText(space.id, words, controller.signal, {
          tasks: includeTasks,
          limit: 8,
        })
          .then(
            (said): { hits: Hit[]; error: string | null } => ({
              hits: said.map<Hit>((hit, index) => {
                const isTask = hit.kind === "task";
                const conversationId =
                  new URL(hit.href, "https://misty.invalid").searchParams.get("conversation") ?? "";
                const spaceName = spaceNavigationName(space);
                const snippet = hit.text ? snippetText(hit.text, words) : undefined;
                return {
                  id: `${hit.kind}:${space.id}:${hit.id}`,
                  group: isTask ? "Tasks" : "Messages",
                  title: hit.title,
                  description: snippet || spaceName,
                  detail: snippet ? spaceName : undefined,
                  leading: isTask ? spaceIcons.projects : spaceIcons.chat,
                  match: Math.max(fieldScore(words, hit.title, hit.text), 5 - index * 0.2),
                  at: hit.updatedAt,
                  onOpen: () =>
                    openMobilePlace(
                      isTask
                        ? { kind: "section", spaceId: space.id, section: "tasks" }
                        : {
                            kind: "channel",
                            spaceId: space.id,
                            conversationId,
                            messageId: hit.id,
                          },
                    ),
                };
              }),
              error: null,
            }),
            (reason: unknown): { hits: Hit[]; error: string | null } => ({
              hits: [],
              error: reason instanceof Error && reason.message ? reason.message : "Search failed.",
            }),
          )
          .then(({ hits, error }) => {
            if (controller.signal.aborted) return;
            setFound((current) =>
              current.key === key
                ? {
                    key,
                    hits: [...current.hits, ...hits],
                    waiting: Math.max(0, current.waiting - 1),
                    error: current.error ?? error,
                  }
                : current,
            );
          });
    }, 180);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, enabled]);

  const retry = useCallback(() => setRetryNonce((count) => count + 1), []);
  if (!enabled) return { hits: [] as Hit[], waiting: 0, error: null, retry };
  if (found.key === key) return { ...found, retry };
  return { hits: [] as Hit[], waiting: spaces.length, error: null, retry };
}

export function SearchScreen() {
  const stack = useStack();
  const { user } = useAuth();
  const spaces = useSpacesStore((state) => state.spaces);
  const activeSpaceId = useMobileNavigation((state) => state.activeSpaceId);
  const [raw, setRaw] = useState("");
  const parsed = useMemo(() => parseMobileSearch(raw), [raw]);
  const currentSpace = useMemo(
    () => spaces.find((space) => space.id === activeSpaceId) ?? spaces[0],
    [spaces, activeSpaceId],
  );
  const targetSpaces = useMemo(
    () => (parsed.scope === "space" ? (currentSpace ? [currentSpace] : []) : spaces),
    [parsed.scope, currentSpace, spaces],
  );

  const needsSpaceData =
    parsed.typed &&
    (parsed.scope === "all" || parsed.scope === "agents" || parsed.scope === "space");
  const channels = useChannels(targetSpaces, needsSpaceData);
  const agentsBySpace = useSpaceAgentsForSearch(targetSpaces, needsSpaceData);
  const remote = useRemoteHits(targetSpaces, parsed.text, parsed.scope);

  const local = useMemo<Hit[]>(() => {
    if (!parsed.typed) return [];
    const hits: Hit[] = [];
    const { scope, text } = parsed;

    if (scope === "all") {
      for (const space of spaces) {
        const name = spaceNavigationName(space);
        const match = matchScore(name, text);
        if (!match) continue;
        hits.push({
          id: `space:${space.id}`,
          group: "Spaces",
          title: name,
          leading: (
            <SpaceAvatar
              space={space}
              className="size-4 rounded-sm"
              fallbackClassName="text-micro font-semibold"
            />
          ),
          match,
          onOpen: () => openMobilePlace({ kind: "space", spaceId: space.id }),
        });
      }
    }

    if (scope === "all" || scope === "agents" || scope === "space") {
      for (const space of targetSpaces) {
        const spaceName = spaceNavigationName(space);
        const spaceConversations = channels[space.id] ?? [];
        const representedChannels = new Set<string>();
        const agentEntry = agentsBySpace[space.id];
        const agents = agentEntry && "agents" in agentEntry ? agentEntry.agents : [];

        for (const agent of agents) {
          const match = text ? fieldScore(text, agent.name, agent.description) : 1;
          if (!match) continue;
          const channel = spaceConversations.find(
            (conversation) =>
              !conversation.archived_at &&
              conversation.kind === "agent" &&
              conversation.agent_id === agent.id,
          );
          if (channel) representedChannels.add(channel.id);
          hits.push({
            id: `agent:${space.id}:${agent.id}`,
            group: "Agents",
            title: agent.name,
            description: spaceName,
            leading: <AgentAvatar agent={agent} face />,
            match,
            onOpen: () =>
              openMobilePlace(
                channel
                  ? { kind: "channel", spaceId: space.id, conversationId: channel.id }
                  : { kind: "space", spaceId: space.id },
              ),
          });
        }

        for (const conversation of spaceConversations) {
          if (conversation.archived_at || conversation.is_orchestrator) continue;
          const title = conversationName(conversation, user?.id);
          if (conversation.kind === "agent") {
            if (representedChannels.has(conversation.id)) continue;
            const match = text ? matchScore(title, text) : 1;
            if (!match) continue;
            hits.push({
              id: `agent-channel:${conversation.id}`,
              group: "Agents",
              title,
              description: spaceName,
              leading: <AgentAvatar agent={undefined} face />,
              match,
              onOpen: () =>
                openMobilePlace({
                  kind: "channel",
                  spaceId: space.id,
                  conversationId: conversation.id,
                }),
            });
            continue;
          }
          if (scope === "agents") continue;
          const match = text ? matchScore(title, text) : 1;
          if (!match) continue;
          hits.push({
            id: `channel:${conversation.id}`,
            group: "Channels",
            title,
            description: spaceName,
            leading: conversation.kind === "voice" ? spaceIcons.voice : spaceIcons.channel,
            match,
            onOpen: () =>
              openMobilePlace(
                conversation.kind === "voice"
                  ? { kind: "space", spaceId: space.id }
                  : { kind: "channel", spaceId: space.id, conversationId: conversation.id },
              ),
          });
        }
      }
    }

    if (scope === "all" || scope === "settings") {
      for (const setting of mobileSettingEntries) {
        const match = text ? fieldScore(text, setting.label, ...setting.keywords) : 1;
        if (!match) continue;
        hits.push({
          id: `setting:${setting.id}`,
          group: "Settings",
          title: setting.label,
          leading: setting.leading,
          match,
          onOpen: () => openMobileSettingTarget(setting.target, stack),
        });
      }
    }

    return hits;
  }, [parsed, spaces, targetSpaces, channels, agentsBySpace, user?.id, stack]);

  const shown = useMemo(() => {
    const all = [...local, ...remote.hits];
    return groups
      .map((group) => ({
        group,
        hits: all
          .filter((hit) => hit.group === group)
          .sort((a, b) => b.match - a.match)
          .slice(0, group === "Messages" ? 20 : 8),
      }))
      .filter((entry) => entry.hits.length > 0);
  }, [local, remote.hits]);

  const awaitingMessageChars = parsed.scope === "messages" && parsed.text.length < 2;
  const showNoResults =
    parsed.typed && !awaitingMessageChars && !shown.length && !remote.waiting && !remote.error;

  return (
    <StackPage>
      <LargeTitleHeader title="Search" />
      <div className="px-4 pt-1 pb-3">
        <div className="flex items-center gap-2">
          <Input
            type="search"
            aria-label="Search"
            placeholder="Search Spaces, channels, agents and messages"
            value={raw}
            onChange={(event) => setRaw(event.target.value)}
          />
          {raw ? (
            <IconButton label="Clear search" variant="quiet" size="sm" onClick={() => setRaw("")}>
              <X aria-hidden="true" />
            </IconButton>
          ) : null}
        </div>
      </div>
      <Separator />
      <div className="flex flex-col gap-3 px-2 pt-2 pb-8">
        {showNoResults ? (
          <EmptyState inline title={`Nothing matches “${parsed.text || raw.trim()}”`} />
        ) : null}
        {shown.map(({ group, hits }) => (
          <section key={group} aria-label={group} className="flex flex-col">
            <SectionHeading title={group} />
            {hits.map((hit) => (
              <ListRow
                key={hit.id}
                label={hit.title}
                leading={hit.leading}
                description={hit.description}
                trailing={
                  hit.detail ? (
                    <Text size="caption" tone="muted">
                      {hit.detail}
                    </Text>
                  ) : undefined
                }
                state={hit.at ? { kind: "time", at: hit.at } : undefined}
                onOpen={hit.onOpen}
              />
            ))}
          </section>
        ))}
        {parsed.typed && remote.waiting > 0 ? <PaneLoading label="Searching" inline /> : null}
        {parsed.typed && !remote.waiting && remote.error ? (
          <ErrorState
            inline
            title="Search couldn’t finish"
            line={remote.error}
            action={{ label: "Try again", variant: "secondary", onClick: remote.retry }}
          />
        ) : null}
      </div>
    </StackPage>
  );
}
