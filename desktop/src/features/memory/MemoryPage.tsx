import { Pause, Play, RefreshCw } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  MemoryGraph,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  notify,
  OverflowFadeText,
  PaneLoading,
  SearchField,
  Slider,
  Text,
  useNow,
  type MemoryPart,
} from "@misty/ui";
import { agoText } from "@misty/work/files/file_kinds";
import { brainBegan, brainOf, isRefreshing } from "@misty/work/memory/memory_brain";
import type { MemoryGraphData, MemoryRefresh } from "@misty/work/memory/memory_types";
import { useSpacesStore, useWindowSpace } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { MemoryPanel } from "./MemoryPanel";
import { memoryAPI } from "./memory_api";
import { useMemory } from "./memory_store";
import { useMemoryNews } from "./use_memory_news";

const DAY = 86_400_000;
const PATIENCE_MS = 120_000;
const GROW_MS = 6000;
const FRAME_MS = 50;

const dayText = (at: number) =>
  new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric" });

/** Asked for, and not so long ago that its computer must be asleep. */
const isBusy = (refresh: MemoryRefresh, now: number) =>
  isRefreshing(refresh) && now - Date.parse(refresh.asked_at ?? "") < PATIENCE_MS;

function refreshText(refresh: MemoryRefresh, now: number): string {
  if (isRefreshing(refresh))
    return isBusy(refresh, now) ? "Refreshing…" : "Waiting for your computer";
  if (!refresh.last_at) return refresh.every_minutes ? "Not refreshed yet" : "Refresh is off";
  if (refresh.last_state === "failed") return "Couldn't refresh";
  return `Refreshed ${agoText(Date.parse(refresh.last_at), now).toLowerCase()}`;
}

function RefreshNow({ refresh }: { refresh: MemoryRefresh }) {
  const now = useNow();
  const ask = () =>
    memoryAPI
      .updateRefresh({ now: true })
      .then(() => useMemory.getState().load())
      .catch((reason: unknown) => notify({ message: errorText(reason), tone: "error" }));
  return (
    <>
      <Text size="meta" tone="muted" aria-live="polite">
        {refreshText(refresh, now)}
      </Text>
      <IconButton label="Refresh now" disabled={isBusy(refresh, now)} onClick={() => void ask()}>
        <RefreshCw />
      </IconButton>
    </>
  );
}

/** Goes back to any day since the first memory, or plays the brain growing up to now. */
function TimeBar({
  began,
  now,
  at,
  onChange,
}: {
  began: number;
  now: number;
  at: number | null;
  onChange: (at: number | null) => void;
}) {
  const [playing, setPlaying] = useState(false);
  const days = Math.max(1, Math.ceil((now - began) / DAY));
  const day = at === null ? days : Math.max(0, days - Math.ceil((now - at) / DAY));
  useEffect(() => {
    if (!playing) return;
    const start =
      performance.now() - (((at ?? began) - began) / Math.max(1, now - began)) * GROW_MS;
    const timer = setInterval(() => {
      const share = (performance.now() - start) / GROW_MS;
      if (share >= 1) setPlaying(false);
      onChange(share >= 1 ? null : began + share * (now - began));
    }, FRAME_MS);
    return () => clearInterval(timer);
    // The clock and the date it moves must not start it over.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, began]);
  const text = at === null ? "Today" : dayText(at);
  return (
    <div className="flex items-center gap-2 pr-3.5 pl-2 pb-2">
      <IconButton
        label={playing ? "Pause" : "Watch it grow"}
        onClick={() => {
          if (!playing && at === null) onChange(began);
          setPlaying(!playing);
        }}
      >
        {playing ? <Pause /> : <Play />}
      </IconButton>
      <Slider
        aria-label="Date"
        aria-valuetext={text}
        min={0}
        max={days}
        value={[day]}
        onValueChange={([next]) => {
          setPlaying(false);
          onChange(next === undefined || next >= days ? null : now - (days - next) * DAY);
        }}
      />
      <Text size="meta" tone="muted" className="w-14 text-right">
        {text}
      </Text>
    </div>
  );
}

function BrainView({
  toolbar,
  data,
  spaceName,
  query,
  onQuery,
}: {
  toolbar: ReactNode;
  data: MemoryGraphData;
  spaceName: string;
  query: string;
  onQuery: (query: string) => void;
}) {
  const now = useNow();
  const brain = useMemo(() => brainOf(data), [data]);
  const began = useMemo(() => brainBegan(brain, now), [brain, now]);
  const [part, setPart] = useState<MemoryPart | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const [pointed, setPointed] = useState<string | null>(null);
  const [at, setAt] = useState<number | null>(null);
  const moment = at ?? Number.POSITIVE_INFINITY;
  const labels = useMemo(() => new Map(brain.nodes.map((node) => [node.id, node.label])), [brain]);
  const count = brain.nodes.filter(
    (node) =>
      !node.subject &&
      node.part !== "now" &&
      node.at <= moment &&
      (node.until ?? Infinity) > moment,
  ).length;
  const caption =
    (pointed && labels.get(pointed)) ||
    (brain.nodes.length === 0
      ? "Nothing yet. It fills itself as you and your agents work."
      : `${count} ${count === 1 ? "memory" : "memories"}${at === null ? "" : ` on ${dayText(at)}`}`);
  const open = (id: string | null) => {
    setOpenId(id);
    if (id) onQuery("");
  };
  const zoom = (next: MemoryPart | null) => {
    setPart(next);
    open(null);
    onQuery("");
  };
  return (
    <FramedPage
      toolbar={toolbar}
      autoSaveId="memory"
      workMinWidth={320}
      end={{
        id: "memory-list",
        label: "Resize the memory list",
        width: 300,
        minWidth: 240,
        maxWidth: 520,
        content: (
          <MemoryPanel
            data={data}
            brain={brain}
            spaceName={spaceName}
            at={moment}
            part={part}
            openId={openId}
            query={query}
            onPart={zoom}
            onOpen={open}
          />
        ),
      }}
    >
      <div className="flex min-h-0 flex-1 flex-col">
        <Text as="div" size="meta" tone="muted" className="min-w-0 px-3.5 pt-2.5">
          <OverflowFadeText>{caption}</OverflowFadeText>
        </Text>
        <MemoryGraph
          nodes={brain.nodes}
          links={brain.links}
          at={moment}
          part={part}
          onPartChange={zoom}
          selectedId={openId}
          onSelect={open}
          onPointAt={setPointed}
          className="min-h-0 flex-1"
        />
        {brain.nodes.length ? <TimeBar began={began} now={now} at={at} onChange={setAt} /> : null}
      </div>
    </FramedPage>
  );
}

/** What agents remember in a Space, as a brain that fills itself. */
export function MemoryPage() {
  const spaces = useSpacesStore((state) => state.spaces);
  const windowSpace = useWindowSpace();
  const [chosen, setChosen] = useState("");
  const [query, setQuery] = useState("");
  const { data, problem, spaceId, open, load } = useMemory();
  const space = spaces.find((item) => item.id === chosen) ?? windowSpace ?? spaces[0];
  const id = space?.id ?? "";
  useMemoryNews();
  useEffect(() => {
    if (id) void open(id);
  }, [id, open]);
  const shown = spaceId === id ? data : null;
  const toolbar = (
    <FramedBar
      start={
        <>
          <Text as="h1" size="page" weight="semibold" tone="bright">
            Memory
          </Text>
          {space ? (
            <DropdownMenu>
              <MenuTrigger label="Space" value={space.name} />
              <DropdownMenuContent align="start">
                <MenuRadioGroup
                  value={id}
                  onValueChange={(next) => {
                    setChosen(next);
                    setQuery("");
                  }}
                >
                  {spaces.map((item) => (
                    <MenuRadioItem key={item.id} value={item.id} label={item.name} />
                  ))}
                </MenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null}
        </>
      }
    >
      {shown ? <RefreshNow refresh={shown.refresh} /> : null}
      {shown ? (
        <SearchField
          aria-label="Search memory"
          placeholder="Search"
          containerClassName="w-44"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
      ) : null}
    </FramedBar>
  );
  if (shown) {
    return (
      <BrainView
        key={id}
        toolbar={toolbar}
        data={shown}
        spaceName={space?.name ?? ""}
        query={query}
        onQuery={setQuery}
      />
    );
  }
  return (
    <FramedPage toolbar={toolbar}>
      {problem ? (
        <ErrorState
          title="Memory couldn't load"
          line={problem}
          action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
        />
      ) : space ? (
        <PaneLoading label="Memory" />
      ) : (
        <EmptyState title="Join or create a Space to start remembering" />
      )}
    </FramedPage>
  );
}
