import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  CommandPalette,
  CommandPaletteGroup,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPaletteMatch,
  LargeTitleHeader,
  OverflowFadeText,
  PaneLoading,
  Separator,
  StackPage,
  Text,
  spaceIcons,
} from "@misty/ui";
import { useAuth } from "@/features/account";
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
import { shortAgo } from "@/features/agents";
import { useNow } from "@/shared/hooks/use_now";
import { markSlotClass } from "@/layouts/DesktopLayout/styles";
import {
  excerpt,
  fieldScore,
  markParts,
  matchScore,
  type Part,
} from "@/layouts/DesktopLayout/search/search_rank";
import { openMobilePlace, type MobilePlace } from "@/layouts/MobileLayout/mobile_navigation";

type Hit = {
  id: string;
  group: "Spaces" | "Channels" | "Tasks" | "Messages";
  title: string;
  detail?: string;
  excerpt?: Part[];
  mark: ReactNode;
  match: number;
  at?: string;
  place: MobilePlace;
};

const ChannelIcon = spaceIcons.channel;
const VoiceIcon = spaceIcons.voice;
const MessageIcon = spaceIcons.chat;
const TaskIcon = spaceIcons.projects;
const groups: Hit["group"][] = ["Spaces", "Channels", "Tasks", "Messages"];

function Marked({ parts }: { parts: Part[] }) {
  return (
    <>
      {parts.map((part, index) =>
        part.marked ? (
          <CommandPaletteMatch key={index}>{part.text}</CommandPaletteMatch>
        ) : (
          <span key={index}>{part.text}</span>
        ),
      )}
    </>
  );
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

function useMessageHits(spaces: Space[], words: string) {
  const [found, setFound] = useState<{ key: string; hits: Hit[]; waiting: number }>({
    key: "",
    hits: [],
    waiting: 0,
  });
  const spacesKey = spaces.map((space) => space.id).join(",");
  const key = `${spacesKey}\n${words}`;
  useEffect(() => {
    if (words.length < 2 || !spaces.length) return;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      setFound({ key, hits: [], waiting: spaces.length });
      for (const space of spaces)
        void searchSpaceText(space.id, words, controller.signal, { tasks: true, limit: 8 })
          .then((said) =>
            said.map<Hit>((hit, index) => {
              const isTask = hit.kind === "task";
              const conversationId =
                new URL(hit.href, "https://misty.invalid").searchParams.get("conversation") ?? "";
              return {
                id: `${hit.kind}:${hit.id}`,
                group: isTask ? "Tasks" : "Messages",
                title: hit.title,
                detail: spaceNavigationName(space),
                excerpt: hit.text ? excerpt(hit.text, words) : undefined,
                mark: isTask ? <TaskIcon aria-hidden /> : <MessageIcon aria-hidden />,
                match: Math.max(fieldScore(words, hit.title, hit.text), 5 - index * 0.2),
                at: hit.updatedAt,
                place: isTask
                  ? { kind: "section", spaceId: space.id, section: "tasks" }
                  : { kind: "channel", spaceId: space.id, conversationId, messageId: hit.id },
              };
            }),
          )
          .catch(() => [] as Hit[])
          .then((hits) => {
            if (controller.signal.aborted) return;
            setFound((current) =>
              current.key === key
                ? { key, hits: [...current.hits, ...hits], waiting: current.waiting - 1 }
                : current,
            );
          });
    }, 180);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return found.key === key ? found : { key, hits: [], waiting: words.length < 2 ? 0 : 1 };
}

export function SearchScreen() {
  const { user } = useAuth();
  const now = useNow();
  const spaces = useSpacesStore((state) => state.spaces);
  const [raw, setRaw] = useState("");
  const [active, setActive] = useState("");
  const words = raw.trim();
  const typed = words.length > 0;
  const channels = useChannels(spaces, typed);
  const messages = useMessageHits(spaces, words);
  const local = useMemo<Hit[]>(() => {
    if (!typed) return [];
    const hits: Hit[] = [];
    for (const space of spaces) {
      const name = spaceNavigationName(space);
      const spaceMatch = matchScore(name, words);
      if (spaceMatch)
        hits.push({
          id: `space:${space.id}`,
          group: "Spaces",
          title: name,
          mark: (
            <SpaceAvatar
              space={space}
              className="size-4 rounded-sm"
              fallbackClassName="text-micro font-semibold"
            />
          ),
          match: spaceMatch,
          place: { kind: "space", spaceId: space.id },
        });
      for (const conversation of channels[space.id] ?? []) {
        if (conversation.archived_at || conversation.is_orchestrator) continue;
        const title = conversationName(conversation, user?.id);
        const match = matchScore(title, words);
        if (!match) continue;
        hits.push({
          id: `channel:${conversation.id}`,
          group: "Channels",
          title,
          detail: name,
          mark:
            conversation.kind === "voice" ? <VoiceIcon aria-hidden /> : <ChannelIcon aria-hidden />,
          match,
          place:
            conversation.kind === "voice"
              ? { kind: "space", spaceId: space.id }
              : { kind: "channel", spaceId: space.id, conversationId: conversation.id },
        });
      }
    }
    return hits;
  }, [typed, spaces, channels, words, user?.id]);
  const shown = useMemo(() => {
    const all = [...local, ...messages.hits];
    return groups
      .map((group) => ({
        group,
        hits: all
          .filter((hit) => hit.group === group)
          .sort((a, b) => b.match - a.match)
          .slice(0, group === "Messages" ? 20 : 8),
      }))
      .filter((entry) => entry.hits.length);
  }, [local, messages.hits]);
  return (
    <StackPage className="flex flex-col">
      <LargeTitleHeader title="Search" />
      <CommandPalette shouldFilter={false} loop value={active} onValueChange={setActive}>
        <CommandPaletteInput
          className="px-4 pt-2 pb-3"
          placeholder="Search Spaces, channels and messages"
          value={raw}
          onValueChange={setRaw}
        />
        <Separator />
        <CommandPaletteList className="min-h-0 px-2 pt-1.5 pb-2">
          {typed && !shown.length && !messages.waiting ? (
            <Text
              wrap
              as="div"
              size="meta"
              tone="muted"
              className="px-3 py-7 text-center leading-(--text-body--line-height)"
            >
              {`Nothing matches “${words}”`}
            </Text>
          ) : null}
          {shown.map(({ group, hits }) => (
            <CommandPaletteGroup key={group}>
              {hits.map((hit) => (
                <CommandPaletteItem
                  key={hit.id}
                  value={hit.id}
                  twoLines={Boolean(hit.excerpt?.length)}
                  onSelect={() => openMobilePlace(hit.place)}
                >
                  <Text bare tone="muted" className={markSlotClass}>
                    {hit.mark}
                  </Text>
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <OverflowFadeText>
                      <Marked parts={markParts(hit.title, words)} />
                    </OverflowFadeText>
                    {hit.excerpt?.length ? (
                      <Text
                        size="caption"
                        tone="muted"
                        className="leading-(--text-body--line-height)"
                      >
                        <Marked parts={hit.excerpt} />
                      </Text>
                    ) : null}
                  </span>
                  {hit.detail || hit.at ? (
                    <span className="flex max-w-2/5 min-w-0 items-center gap-2">
                      {hit.detail ? (
                        <Text size="caption" tone="muted" className="min-w-0">
                          {hit.detail}
                        </Text>
                      ) : null}
                      {hit.at ? (
                        <Text size="caption" tone="muted" className="flex-none">
                          {shortAgo(hit.at, now)}
                        </Text>
                      ) : null}
                    </span>
                  ) : null}
                </CommandPaletteItem>
              ))}
            </CommandPaletteGroup>
          ))}
          {typed && messages.waiting > 0 ? <PaneLoading label="Searching" inline /> : null}
        </CommandPaletteList>
      </CommandPalette>
    </StackPage>
  );
}
