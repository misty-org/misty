import { useCallback, useEffect, useMemo, useState } from "react";
import { Bot, List, MessagesSquare, PanelsTopLeft } from "lucide-react";
import {
  CommandPalette,
  CommandPaletteList,
  ErrorState,
  StackPage,
  Button,
  spaceIcons,
  useStack,
  renderIcon,
  appIcons,
} from "@misty/ui";
import { SearchControls } from "@/features/search/SearchControls";
import { SearchGroups } from "@/features/search/SearchGroups";
import { grouped, rankHits } from "@/features/search/search_groups";
import type { SearchHit as Hit } from "@/features/search/search_types";
import { icon, spaceGroups, spaceIcons as resultIcons } from "@/features/search/SearchIcons";
import { useAuth } from "@/features/account";
import { AgentAvatar } from "@/features/agents";
import { useBotsStore } from "@/features/sessions/bots_store";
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
import { mobileFilters, parseMobileSearch, type MobileSearchScope } from "./mobile_search_query";
import { mobileSettingEntries, openMobileSettingTarget } from "./SearchSettings";

const destinations = [
  { id: "work", label: "Work", icon: PanelsTopLeft },
  { id: "tasks", label: "Tasks", icon: List },
  { id: "spaces", label: "Chats", icon: MessagesSquare },
  { id: "you", label: "You", icon: appIcons.you },
] as const;
const places = destinations.map((place) => ({
  ...place,
  open: () => useMobileNavigation.getState().setTab(place.id),
}));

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
                const snippet = hit.text ? excerpt(hit.text, words) : undefined;
                return {
                  id: `${hit.kind}:${space.id}:${hit.id}`,
                  kind: isTask ? "space" : "messages",
                  also: ["space"],
                  group: spaceGroups[hit.kind],
                  title: hit.title,
                  excerpt: snippet,
                  detail: spaceName,
                  icon: icon(resultIcons[hit.kind]),
                  match: Math.max(fieldScore(words, hit.title, hit.text), 5 - index * 0.2),
                  updatedAt: hit.updatedAt,
                  open: () =>
                    openMobilePlace(
                      isTask
                        ? {
                            kind: "section",
                            spaceId: space.id,
                            section: "tasks",
                            taskSearch: "?" + new URLSearchParams({ task: hit.id }),
                          }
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
  const botsById = useBotsStore((state) => state.botsById);
  const botsHydrated = useBotsStore((state) => state.hydrated);
  const botAccount = useBotsStore((state) => state.account);
  const activeSpaceId = useMobileNavigation((state) => state.activeSpaceId);
  const active = useMobileNavigation((state) => state.searchOpen) && !stack?.canGoBack;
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
    active &&
    parsed.typed &&
    (parsed.scope === "all" || parsed.scope === "agents" || parsed.scope === "space");
  const channels = useChannels(targetSpaces, needsSpaceData);
  const agentsBySpace = useSpaceAgentsForSearch(targetSpaces, needsSpaceData);
  const remote = useRemoteHits(targetSpaces, active ? parsed.text : "", parsed.scope);

  useEffect(() => {
    const accountId = user?.id ?? "";
    if (!active || !parsed.typed || !accountId) return;
    if (parsed.scope !== "all" && parsed.scope !== "agents") return;
    if (!botsHydrated || botAccount !== accountId) {
      void useBotsStore.getState().hydrate(accountId).catch(() => undefined);
    }
  }, [active, parsed.typed, parsed.scope, user?.id, botsHydrated, botAccount]);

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
          kind: "space",
          group: "Spaces",
          title: name,
          icon: (
            <SpaceAvatar
              space={space}
              className="size-4 rounded-sm"
              fallbackClassName="text-micro font-semibold"
            />
          ),
          match,
          open: () => openMobilePlace({ kind: "space", spaceId: space.id }),
        });
      }
    }

    if (scope === "all" || scope === "agents") {
      const accountId = user?.id ?? "";
      for (const bot of Object.values(botsById)) {
        if (bot.archived) continue;
        if (accountId && bot.account && bot.account !== "local" && bot.account !== accountId) {
          continue;
        }
        const match = text ? fieldScore(text, bot.name, bot.deviceName, bot.provider) : 1;
        if (!match) continue;
        hits.push({
          id: `bot:${bot.botId}`,
          kind: "chats",
          group: "Bots",
          title: bot.name,
          detail: bot.deviceName || bot.deviceId,
          icon: <Bot className="size-4 text-cream-muted" aria-hidden />,
          match,
          open: () => openMobilePlace({ kind: "bot", botId: bot.botId }),
        });
      }
    }

    if (scope === "all" || scope === "agents" || scope === "space") {
      for (const space of targetSpaces) {
        const spaceName = spaceNavigationName(space);
        const spaceConversations = space.is_personal ? [] : (channels[space.id] ?? []);
        const representedChannels = new Set<string>();
        const agentEntry = agentsBySpace[space.id];
        const agents = agentEntry && "agents" in agentEntry ? agentEntry.agents : [];

        for (const agent of agents) {
          const match = text ? fieldScore(text, agent.name, agent.description) : 1;
          if (!match) continue;
          const channel = spaceConversations.find(
            (conversation) =>
              conversation.readable !== false &&
              !conversation.archived_at &&
              conversation.kind === "agent" &&
              conversation.agent_id === agent.id,
          );
          if (channel) representedChannels.add(channel.id);
          hits.push({
            id: `agent:${space.id}:${agent.id}`,
            kind: "chats",
            also: ["space"],
            group: "Agents",
            title: agent.name,
            detail: spaceName,
            icon: <AgentAvatar agent={agent} face />,
            match,
            open: () =>
              openMobilePlace(
                channel
                  ? { kind: "channel", spaceId: space.id, conversationId: channel.id }
                  : { kind: "space", spaceId: space.id },
              ),
          });
        }

        for (const conversation of spaceConversations) {
          if (conversation.archived_at || conversation.readable === false) continue;
          const title = conversationName(conversation, user?.id);
          if (conversation.kind === "agent") {
            if (representedChannels.has(conversation.id)) continue;
            const match = text ? matchScore(title, text) : 1;
            if (!match) continue;
            hits.push({
              id: `agent-channel:${conversation.id}`,
              kind: "chats",
              also: ["space"],
              group: "Agents",
              title,
              detail: spaceName,
              icon: <AgentAvatar agent={undefined} face />,
              match,
              open: () =>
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
            kind: "space",
            group: "Channels",
            title,
            detail: spaceName,
            icon: renderIcon(conversation.kind === "voice" ? spaceIcons.voice : spaceIcons.channel),
            match,
            open: () =>
              openMobilePlace(
                conversation.kind === "voice"
                  ? {
                      kind: "section",
                      section: "voice",
                      itemId: conversation.id,
                      spaceId: space.id,
                    }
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
          kind: "settings",
          group: "Settings",
          title: setting.label,
          icon: renderIcon(setting.leading),
          match,
          open: () => openMobileSettingTarget(setting.target, stack),
        });
      }
    }

    return hits;
  }, [parsed, spaces, targetSpaces, channels, agentsBySpace, botsById, user?.id, stack]);

  const kind = parsed.scope === "agents" ? "chats" : parsed.scope;
  const shown = useMemo(() => {
    const { ranked } = rankHits([...local, ...remote.hits], kind, parsed.text);
    return grouped(ranked, kind, parsed.typed);
  }, [local, remote.hits, kind, parsed.text, parsed.typed]);
  const awaitingMessageChars = parsed.scope === "messages" && parsed.text.length < 2;
  const showNoResults =
    parsed.typed && !awaitingMessageChars && !shown.length && !remote.waiting && !remote.error;

  return (
    <StackPage className="flex min-h-0 flex-col overflow-hidden pb-0">
      <CommandPalette label="Search" shouldFilter={false} loop className="flex-1">
        <SearchControls
          kind={kind}
          raw={raw}
          filters={mobileFilters}
          trailing={
            <Button
              variant="quiet"
              className="min-h-10 px-1 text-cream"
              onClick={() => useMobileNavigation.getState().dismissSearch()}
            >
              Cancel
            </Button>
          }
          onChange={setRaw}
        />
        <CommandPaletteList className="min-h-0 flex-1 px-2 pt-2 pb-2">
          <SearchGroups
            text={parsed.text}
            typed={parsed.typed}
            empty={showNoResults}
            groups={shown}
            waiting={remote.waiting > 0}
            places={parsed.typed ? undefined : places}
            run={(hit) => hit.open()}
          />
          {parsed.typed && !remote.waiting && remote.error ? (
            <ErrorState
              inline
              title="Search couldn’t finish"
              line={remote.error}
              action={{ label: "Try again", variant: "secondary", onClick: remote.retry }}
            />
          ) : null}
        </CommandPaletteList>
      </CommandPalette>
    </StackPage>
  );
}
