import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  BackButton,
  Button,
  EmptyState,
  ListRow,
  MemoryDot,
  memoryPart,
  memoryParts,
  notify,
  PaneLoading,
  RowGroup,
  RowGroupSection,
  RowGroupStack,
  Surface,
  Text,
  type MemoryPart,
} from "@misty/ui";
import type { Brain, BrainNode } from "@misty/work/memory/memory_brain";
import type { MemoryGraphData, MemoryHit } from "@misty/work/memory/memory_types";
import { errorText } from "@/shared/lib/format";
import { MemoryDetail } from "./MemoryDetail";
import { MemoryRow } from "./MemoryRow";
import { memoryAPI, memoryFilesAPI } from "./memory_api";
import { useMemory } from "./memory_store";

const FIRST_ROWS = 40;

const hitPart: Record<MemoryHit["kind"], MemoryPart> = {
  fact: "facts",
  event: "past",
  how_to: "how_tos",
};

const fail = (reason: unknown) => notify({ message: errorText(reason), tone: "error" });
const reload = () => useMemory.getState().load();

function AskCard({ title, line, children }: { title: string; line: string; children: ReactNode }) {
  return (
    <Surface tone="card" edge="hairline" radius="lg" className="grid gap-2 p-3">
      <div className="grid gap-0.5">
        <Text size="control" tone="bright" wrap>
          {title}
        </Text>
        <Text size="meta" tone="muted" wrap>
          {line}
        </Text>
      </div>
      <div className="flex gap-1.5">{children}</div>
    </Surface>
  );
}

/** What Misty asks the person: whether to keep a how-to, and where how-tos from a Space they left go. */
function Asks({ data, spaceName }: { data: MemoryGraphData; spaceName: string }) {
  const left = useMemory((state) => state.left);
  const offer = data.offers[0];
  const answer = (keep: boolean) => {
    if (!offer) return;
    void memoryAPI.answerOffer(offer.id, keep, data.space_id).then(() => {
      notify({ message: keep ? "Kept, only for you" : "Not kept" });
      return reload();
    }, fail);
  };
  const move = () => {
    void Promise.all(
      left.map((file) =>
        memoryFilesAPI.move(file.id, {
          target_space_id: data.space_id,
          target_path: file.path,
          expected_version: file.version,
        }),
      ),
    )
      .catch(fail)
      .finally(() => void useMemory.getState().open(data.space_id));
  };
  const soonest = left.reduce(
    (first, file) => Math.min(first, Date.parse(file.move_deadline_at ?? "") || first),
    Number.POSITIVE_INFINITY,
  );
  const days = Number.isFinite(soonest)
    ? Math.max(1, Math.ceil((soonest - Date.now()) / 86_400_000))
    : 30;
  return (
    <>
      {offer ? (
        <AskCard title="Keep this how-to?" line={`“${offer.title}”. ${offer.reason}`}>
          <Button size="sm" variant="secondary" onClick={() => answer(true)}>
            Keep
          </Button>
          <Button size="sm" variant="quiet" onClick={() => answer(false)}>
            Not now
          </Button>
        </AskCard>
      ) : null}
      {left.length ? (
        <AskCard
          title={`Keep ${left.length === 1 ? "a how-to" : `${left.length} how-tos`} from a Space you left?`}
          line={`They go away in ${days} ${days === 1 ? "day" : "days"}. Moved here, they stay only yours.`}
        >
          <Button size="sm" variant="secondary" onClick={move}>
            Move to {spaceName}
          </Button>
        </AskCard>
      ) : null}
    </>
  );
}

function PartList({
  part,
  nodes,
  onOpen,
}: {
  part: MemoryPart;
  nodes: BrainNode[];
  onOpen: (id: string) => void;
}) {
  const [most, setMost] = useState(FIRST_ROWS);
  const info = memoryPart(part);
  return (
    <>
      <div className="grid gap-1 px-2">
        <Text as="h2" size="body" weight="medium" tone="bright">
          {info.name}
        </Text>
        <Text size="meta" tone="muted" wrap>
          {info.about}
        </Text>
      </div>
      {nodes.length ? (
        <RowGroup>
          {nodes.slice(0, most).map((node) => (
            <MemoryRow key={node.id} node={node} onOpen={onOpen} />
          ))}
        </RowGroup>
      ) : (
        <EmptyState inline title="Nothing yet" />
      )}
      {nodes.length > most ? (
        <Button variant="quiet" onClick={() => setMost(most + 100)}>
          {nodes.length - most} more
        </Button>
      ) : null}
    </>
  );
}

function Found({
  query,
  spaceId,
  onOpen,
}: {
  query: string;
  spaceId: string;
  onOpen: (id: string) => void;
}) {
  const [hits, setHits] = useState<MemoryHit[] | null>(null);
  useEffect(() => {
    let current = true;
    const timer = setTimeout(() => {
      void memoryAPI.recall(query, spaceId).then(
        (found) => current && setHits(found),
        () => current && setHits([]),
      );
    }, 200);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [query, spaceId]);
  if (!hits) return <PaneLoading label="Searching memory" inline />;
  if (!hits.length) return <EmptyState inline title="Nothing found" />;
  return (
    <RowGroup>
      {hits.map((hit) => (
        <ListRow
          key={hit.id}
          label={hit.line}
          description={hit.owner_name}
          leading={<MemoryDot part={hitPart[hit.kind]} />}
          onOpen={() => onOpen(hit.id)}
        />
      ))}
    </RowGroup>
  );
}

/** The same memories as the graph, as a list: the four parts, one part, or one memory. */
export function MemoryPanel(props: {
  data: MemoryGraphData;
  brain: Brain;
  spaceName: string;
  at: number;
  part: MemoryPart | null;
  openId: string | null;
  query: string;
  onPart: (part: MemoryPart | null) => void;
  onOpen: (id: string | null) => void;
}) {
  const { data, brain, at, part, openId, onPart, onOpen } = props;
  const query = props.query.trim();
  const byPart = useMemo(() => {
    const out: Record<MemoryPart, BrainNode[]> = { now: [], past: [], facts: [], how_tos: [] };
    for (const node of brain.nodes) {
      if (!node.subject && node.at <= at && (node.until ?? Infinity) > at)
        out[node.part].push(node);
    }
    for (const list of Object.values(out)) list.sort((a, b) => b.at - a.at);
    return out;
  }, [brain, at]);
  const back = !query && (openId || part);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-2.5">
      {back ? (
        <div className="flex items-center gap-1">
          <BackButton size="sm" onClick={() => (openId ? onOpen(null) : onPart(null))} />
          <Text size="meta" tone="muted">
            {openId && part ? memoryPart(part).name : "All memory"}
          </Text>
        </div>
      ) : null}
      {query ? (
        <Found key={data.space_id} query={query} spaceId={data.space_id} onOpen={onOpen} />
      ) : openId ? (
        <MemoryDetail
          key={openId}
          id={openId}
          data={data}
          spaceName={props.spaceName}
          onOpen={onOpen}
        />
      ) : part ? (
        <PartList key={part} part={part} nodes={byPart[part]} onOpen={onOpen} />
      ) : (
        <RowGroupStack>
          <Asks data={data} spaceName={props.spaceName} />
          <RowGroupSection aria-label="Parts of memory">
            {memoryParts.map((info) => (
              <ListRow
                key={info.id}
                label={info.name}
                description={info.line}
                leading={<MemoryDot part={info.id} />}
                trailing={
                  <Text size="meta" tone="muted">
                    {byPart[info.id].length}
                  </Text>
                }
                onOpen={() => onPart(info.id)}
              />
            ))}
          </RowGroupSection>
        </RowGroupStack>
      )}
    </div>
  );
}
