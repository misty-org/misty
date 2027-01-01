import { memo } from "react";
import { Copy, Lock, LockOpen, Play, Power, Trash2 } from "lucide-react";
import {
  Handle,
  NodeResizer,
  NodeToolbar,
  Position,
  type Node,
  type NodeProps,
} from "@xyflow/react";
import { Badge, cn, IconButton, StateMark, Surface, Text } from "@misty-ui/desktop";
import {
  isContainer,
  isTrigger,
  shownFields,
  valuesOf,
  type Block,
  type BlockLog,
  type Field,
} from "@misty/agent-kit/workflows";
import { BlockIcon } from "./BlockIcon";
import { formOf, isUnfinished, useEditor, useEditorState } from "./workflowEditor";
import { changeBlock, containerSize, removeBlocks, waysOut } from "./workflowGraph";
import { useList } from "./workflowLists";

export type BlockNode = Node<{ block: Block }>;

const dot =
  "size-3! rounded-full! border-2! border-charcoal-bg! bg-charcoal-border-strong! hover:bg-cream-muted!";

function In() {
  return <Handle type="target" position={Position.Left} className={cn(dot, "top-5.5!")} />;
}

function Out({ id, className }: { id: string; className?: string }) {
  return <Handle type="source" id={id} position={Position.Right} className={cn(dot, className)} />;
}

/** The last thing a block did in the run that is shown. */
export const useStep = (id: string): BlockLog | undefined =>
  useEditorState((state) => state.steps.findLast((step) => step.blockId === id));

function StepMark({ step }: { step: BlockLog | undefined }) {
  if (!step || step.status === "skipped") return null;
  const kind = { running: "working", waiting: "waiting", done: "done", failed: "failed" } as const;
  return <StateMark kind={kind[step.status]} label={step.error} />;
}

/** What a field holds, in a few words. */
function brief(field: Field, value: unknown, names: ReadonlyMap<string, string>): string {
  if (value === undefined || value === null || value === "") return "";
  if (field.password) return "Set";
  if (field.options) return field.options.find((option) => option.id === value)?.label ?? "";
  if (field.type === "switch") return value === true ? "On" : "Off";
  if (field.type === "schedule") return "";
  if (Array.isArray(value)) {
    if (field.type === "messages") {
      const asked = (value as { role: string; content: string }[]).findLast(
        ({ role, content }) => role === "user" && content,
      );
      return asked?.content ?? "";
    }
    return value.length ? String(value.length) : "";
  }
  if (typeof value === "string") return names.get(value) ?? value;
  return typeof value === "object" ? "" : String(value);
}

const none: Block["values"] = {};

function useNames(): ReadonlyMap<string, string> {
  const accounts = useList("accounts").items ?? [];
  const workflows = useList("overview").items?.workflows ?? [];
  const tables = useList("tables").items ?? [];
  const bases = useList("bases").items ?? [];
  const files = useList("files").items ?? [];
  const agents = useList("agents").items ?? [];
  const bots = useList("bots").items ?? [];
  return new Map(
    [...accounts, ...workflows, ...tables, ...bases, ...files, ...agents, ...bots].map(
      ({ id, name }) => [id, name] as const,
    ),
  );
}

function Tools({ block, shown }: { block: Block; shown: boolean }) {
  const editor = useEditor();
  const locked = useEditorState((state) => Boolean(state.workflow?.locked));
  const run = useEditorState((state) => state.run);
  const only = useEditorState((state) => state.selected.length === 1);
  const again = run?.endedAt && !block.parentId && !isTrigger(block.type);
  const set = (change: Partial<Block>) =>
    editor.change((workflow) => changeBlock(workflow, block.id, change));
  return (
    <NodeToolbar isVisible={shown && only && !locked} position={Position.Top} offset={8}>
      <Surface
        tone="card"
        edge="hairline"
        radius="lg"
        raised
        className="flex items-center gap-0.5 p-1"
      >
        {block.type === "note" ? null : (
          <>
            <IconButton
              label={again ? "Run from here" : isTrigger(block.type) ? "Run" : "Run up to here"}
              onClick={() =>
                void editor.run(
                  again
                    ? { again: block.id, run: run.id }
                    : isTrigger(block.type)
                      ? { from: block.id }
                      : { until: block.id },
                )
              }
            >
              <Play />
            </IconButton>
            <IconButton
              label={block.enabled ? "Turn off" : "Turn on"}
              onClick={() => set({ enabled: !block.enabled })}
            >
              <Power />
            </IconButton>
          </>
        )}
        <IconButton label="Duplicate" onClick={() => editor.duplicate([block.id])}>
          <Copy />
        </IconButton>
        <IconButton
          label={block.locked ? "Unlock" : "Lock"}
          onClick={() => set({ locked: !block.locked })}
        >
          {block.locked ? <Lock /> : <LockOpen />}
        </IconButton>
        <IconButton
          label="Delete"
          disabled={block.locked}
          onClick={() => editor.change((workflow) => removeBlocks(workflow, [block.id]))}
        >
          <Trash2 />
        </IconButton>
      </Surface>
    </NodeToolbar>
  );
}

function Title({ block, children }: { block: Block; children?: React.ReactNode }) {
  const step = useStep(block.id);
  const forms = useEditorState((state) => state.forms);
  return (
    <div className="flex h-11 items-center gap-2 px-3">
      <BlockIcon type={block.type} />
      <Text size="control" weight="medium" tone="bright" className="min-w-0 flex-1">
        {block.name}
      </Text>
      {children}
      {block.enabled ? (
        step ? (
          <StepMark step={step} />
        ) : isUnfinished(block, forms) ? (
          <Badge tone="amber">Not ready</Badge>
        ) : null
      ) : (
        <Badge>Off</Badge>
      )}
    </div>
  );
}

const edgeOf = (selected: boolean) => (selected ? "bright" : "strong");
const stateOf = (step: BlockLog | undefined) =>
  step?.status === "running" ? "working" : step?.status === "waiting" ? "waiting" : undefined;

export const BlockCard = memo(function BlockCard({
  data: { block },
  selected,
}: NodeProps<BlockNode>) {
  const forms = useEditorState((state) => state.forms);
  const step = useStep(block.id);
  const names = useNames();
  const form = formOf(block.type, forms);
  const values = form ? valuesOf(form.fields, block.values) : none;
  const rows = form
    ? shownFields(form.fields, values)
        .filter(
          (field) => !field.advanced && field.type !== "conditions" && field.type !== "routes",
        )
        .map((field) => ({ field, text: brief(field, values[field.id], names) }))
        .filter(({ text }) => text)
        .slice(0, 4)
    : [];
  const ways = waysOut(block);
  const many = block.type === "condition" || block.type === "router";
  return (
    <>
      <Tools block={block} shown={selected} />
      <Surface
        tone="well"
        radius="lg"
        edge={edgeOf(selected)}
        state={stateOf(step)}
        className={cn("w-64", !block.enabled && "opacity-55")}
      >
        {isTrigger(block.type) ? null : <In />}
        <Title block={block} />
        {rows.length || many ? (
          <div className="flex flex-col gap-1 border-t px-3 py-2">
            {rows.map(({ field, text }) => (
              <div key={field.id} className="flex items-center gap-3">
                <Text size="meta" tone="muted" className="shrink-0">
                  {field.title}
                </Text>
                <Text size="meta" className="min-w-0 flex-1 text-right">
                  {text}
                </Text>
              </div>
            ))}
            {many
              ? ways.map((way) => (
                  <div
                    key={way.id}
                    className="relative -mr-3 flex h-6 items-center justify-end pr-4"
                  >
                    <Text size="meta">{way.label}</Text>
                    <Out id={way.id} />
                  </div>
                ))
              : null}
          </div>
        ) : null}
        {many || !ways.length ? null : <Out id={ways[0]!.id} className="top-5.5!" />}
        {isTrigger(block.type) ? null : (
          <div className="relative flex h-6 items-center justify-end border-t pr-4">
            <Text size="caption" tone="muted">
              If it fails
            </Text>
            <Out id="error" className="bg-tone-red!" />
          </div>
        )}
      </Surface>
    </>
  );
});

/** A loop or a parallel, with the blocks it repeats inside. */
export const ContainerCard = memo(function ContainerCard({
  data: { block },
  selected,
}: NodeProps<BlockNode>) {
  const editor = useEditor();
  const step = useStep(block.id);
  const locked = useEditorState(
    (state) => Boolean(state.workflow?.locked) || Boolean(block.locked),
  );
  const { width, height } = block.size ?? containerSize;
  return (
    <>
      <Tools block={block} shown={selected} />
      <NodeResizer
        isVisible={selected && !locked}
        minWidth={380}
        minHeight={200}
        lineClassName="border-transparent!"
        handleClassName="size-2.5! rounded-xs! border-charcoal-border-strong! bg-charcoal-card!"
        onResizeEnd={(_, size) =>
          editor.change((workflow) =>
            changeBlock(workflow, block.id, {
              position: { x: Math.round(size.x), y: Math.round(size.y) },
              size: { width: Math.round(size.width), height: Math.round(size.height) },
            }),
          )
        }
      />
      <Surface
        tone="faint"
        radius="lg"
        edge={selected ? "bright" : "dashed"}
        state={stateOf(step)}
        className={cn("relative", !block.enabled && "opacity-55")}
        style={{ width, height }}
      >
        <In />
        <Title block={block} />
        <Surface
          tone="card"
          edge="hairline"
          radius="md"
          className="absolute top-20 left-4 flex h-8 items-center gap-1 px-3"
        >
          <Text size="meta">Begin</Text>
          <Handle type="source" id="inside" position={Position.Right} className={dot} />
        </Surface>
        <Out id="after" className="top-5.5!" />
        <Out id="error" className="top-auto! bottom-3 bg-tone-red!" />
      </Surface>
    </>
  );
});

export const NoteCard = memo(function NoteCard({
  data: { block },
  selected,
}: NodeProps<BlockNode>) {
  return (
    <>
      <Tools block={block} shown={selected} />
      <Surface tone="well" radius="lg" edge={edgeOf(selected)} className="w-64 p-3">
        <Text size="meta" wrap className="whitespace-pre-wrap">
          {String(block.values.text || "Write a note")}
        </Text>
      </Surface>
    </>
  );
});

export const cardOf = (type: string) =>
  type === "note" ? "note" : isContainer(type) ? "container" : "block";
