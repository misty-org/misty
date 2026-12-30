import "@xyflow/react/dist/base.css";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ClipboardPaste,
  Copy,
  Hand,
  LayoutGrid,
  Maximize,
  MousePointer2,
  Play,
  Power,
  Redo2,
  Trash2,
  Undo2,
} from "lucide-react";
import {
  Background,
  Panel,
  ReactFlow,
  SelectionMode,
  useReactFlow,
  type Edge as FlowEdge,
  type NodeChangeset,
} from "@xyflow/react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  IconButton,
  MenuItem,
  MenuSeparator,
  Surface,
} from "@misty/ui";
import { isTrigger, type Workflow } from "@misty/workflows";
import { BlockCard, cardOf, ContainerCard, NoteCard, type BlockNode } from "./WorkflowBlockCard";
import { WorkflowEdge } from "./WorkflowEdge";
import { useEditor, useEditorState, useWorkflow } from "./workflow_editor";
import {
  addBlock,
  blockWidth,
  changeBlock,
  connect,
  containerAt,
  dropBlocks,
  mayConnect,
  placeOf,
} from "./workflow_graph";
import { tidy } from "./tidy_workflow";

const nodeTypes = { block: BlockCard, container: ContainerCard, note: NoteCard };
const edgeTypes = { line: WorkflowEdge };

/** What is dragged from the list of blocks onto the canvas. */
export const blockDrag = "application/x-misty-block";

function nodesOf(workflow: Workflow, selected: readonly string[], now: BlockNode[]): BlockNode[] {
  const old = new Map(now.map((node) => [node.id, node]));
  const selectedSet = new Set(selected);
  const nodes: BlockNode[] = [];
  let changed = false;
  const put = (parent: string | undefined) => {
    for (const block of Object.values(workflow.blocks)) {
      if (block.parentId !== parent) continue;
      const before = old.get(block.id);
      const isSelected = selectedSet.has(block.id);
      const draggable = !block.locked;
      const type = cardOf(block.type);
      if (
        before &&
        before.type === type &&
        before.position.x === block.position.x &&
        before.position.y === block.position.y &&
        before.data.block === block &&
        Boolean(before.selected) === isSelected &&
        Boolean(before.draggable) === draggable &&
        (before.parentId ?? undefined) === parent
      ) {
        nodes.push(before);
      } else {
        changed = true;
        nodes.push({
          id: block.id,
          type,
          position: block.position,
          data: before?.data.block === block ? before.data : { block },
          selected: isSelected,
          draggable,
          ...(parent ? { parentId: parent } : {}),
          ...(before?.measured ? { measured: before.measured } : {}),
        });
      }
      put(block.id);
    }
  };
  put(undefined);
  if (!changed && nodes.length === now.length && nodes.every((node, index) => node === now[index]))
    return now;
  return nodes;
}

function Bar({ hand, onHand }: { hand: boolean; onHand(hand: boolean): void }) {
  const editor = useEditor();
  const undo = useEditorState((state) => state.past.length > 0);
  const redo = useEditorState((state) => state.future.length > 0);
  const { fitView } = useReactFlow();
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      raised
      className="flex items-center gap-0.5 p-1"
    >
      <IconButton
        label={hand ? "Select with a drag" : "Move with a drag"}
        aria-pressed={hand}
        onClick={() => onHand(!hand)}
      >
        {hand ? <Hand /> : <MousePointer2 />}
      </IconButton>
      <IconButton label="Undo" shortcut="⌘Z" disabled={!undo} onClick={editor.undo}>
        <Undo2 />
      </IconButton>
      <IconButton label="Redo" shortcut="⇧⌘Z" disabled={!redo} onClick={editor.redo}>
        <Redo2 />
      </IconButton>
      <IconButton
        label="Show everything"
        onClick={() => void fitView({ duration: 200, padding: 40, maxZoom: 1 })}
      >
        <Maximize />
      </IconButton>
    </Surface>
  );
}

/** The blocks of the open workflow and the lines between them. */
export function WorkflowCanvas() {
  const editor = useEditor();
  const workflow = useWorkflow();
  const selected = useEditorState((state) => state.selected);
  const [nodes, setNodes] = useState<BlockNode[]>(() => nodesOf(workflow, selected, []));
  const [lines, setLines] = useState<readonly string[]>([]);
  const [hand, setHand] = useState(true);
  const [target, setTarget] = useState("");
  const frame = useRef<HTMLDivElement>(null);
  const { screenToFlowPosition, flowToScreenPosition, fitView } = useReactFlow();
  const { locked } = workflow;

  useEffect(() => setNodes((now) => nodesOf(workflow, selected, now)), [workflow, selected]);

  const blockIdsKey = Object.keys(workflow.blocks).join("\0");
  const workflowRef = useRef(workflow);
  workflowRef.current = workflow;

  // A chat can add blocks where nobody is looking, and a new one can land outside the view.
  const seen = useRef<ReadonlySet<string> | null>(null);
  useEffect(() => {
    const latest = workflowRef.current;
    const ids = blockIdsKey ? blockIdsKey.split("\0") : [];
    const before = seen.current;
    seen.current = new Set(ids);
    if (!before) return;
    const box = frame.current?.getBoundingClientRect();
    const hidden = ids.some((id) => {
      if (before.has(id) || !box) return false;
      const { x, y } = placeOf(latest, id);
      const from = flowToScreenPosition({ x, y });
      const to = flowToScreenPosition({ x: x + blockWidth, y: y + 60 });
      return from.x < box.left || to.x > box.right || from.y < box.top || to.y > box.bottom;
    });
    if (!hidden) return;
    // New blocks count toward the fit only once they have been drawn and measured.
    const later = setTimeout(() => void fitView({ duration: 200, padding: 40, maxZoom: 1 }), 100);
    return () => clearTimeout(later);
  }, [blockIdsKey, fitView, flowToScreenPosition]);

  const edgeTargetParentKey = workflow.edges
    .map((edge) => (workflow.blocks[edge.target]?.parentId ? "1" : "0"))
    .join("");
  const edges = useMemo<FlowEdge[]>(
    () =>
      workflow.edges.map((edge, index) => ({
        id: edge.id,
        source: edge.source,
        sourceHandle: edge.sourceHandle,
        target: edge.target,
        type: "line",
        selected: lines.includes(edge.id),
        // A line inside a loop stands above the loop's own fill.
        zIndex: edgeTargetParentKey[index] === "1" ? 1 : 0,
      })),
    [workflow.edges, edgeTargetParentKey, lines],
  );

  const onNodesChange = useCallback(
    (changes: NodeChangeset<BlockNode>) => {
      setNodes((now) => changes.applyTo(now));
      const picks = changes.getByType("select");
      if (!picks.length) return;
      const next = new Set(editor.store.getState().selected);
      for (const pick of picks)
        if (pick.selected) next.add(pick.id);
        else next.delete(pick.id);
      editor.select([...next], next.size === 1 ? "editor" : undefined);
    },
    [editor],
  );

  const remove = () => {
    if (lines.length) {
      editor.change((now) => ({
        ...now,
        edges: now.edges.filter((edge) => !lines.includes(edge.id)),
      }));
      setLines([]);
    }
    editor.removeSelected();
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    const at = event.target as HTMLElement;
    if (at.closest("input, textarea, [contenteditable=true]")) return;
    const command = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    const act =
      key === "delete" || key === "backspace"
        ? remove
        : !command
          ? undefined
          : key === "z"
            ? event.shiftKey
              ? editor.redo
              : editor.undo
            : key === "c"
              ? editor.copySelected
              : key === "v"
                ? editor.paste
                : key === "d"
                  ? () => editor.duplicate(selected)
                  : key === "a"
                    ? () => editor.select(Object.keys(workflow.blocks))
                    : undefined;
    if (!act) return;
    event.preventDefault();
    event.stopPropagation();
    act();
  };

  const onDrop = (event: React.DragEvent) => {
    const dragged = event.dataTransfer.getData(blockDrag);
    if (!dragged) return;
    event.preventDefault();
    const { type, name, values } = JSON.parse(dragged) as {
      type: string;
      name: string;
      values?: Record<string, unknown>;
    };
    const point = screenToFlowPosition({ x: event.clientX, y: event.clientY });
    editor.change((now) => {
      const parentId = isTrigger(type) ? undefined : containerAt(now, point);
      const origin = parentId ? placeOf(now, parentId) : { x: 0, y: 0 };
      const made = addBlock(now, {
        type,
        name,
        values,
        parentId,
        position: { x: point.x - origin.x - blockWidth / 2, y: point.y - origin.y - 22 },
      });
      requestAnimationFrame(() => editor.select([made.id], "editor"));
      return made.workflow;
    });
  };

  const block = workflow.blocks[target];
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div
          ref={frame}
          data-testid="workflow-canvas"
          className="relative min-h-0 min-w-0 flex-1 bg-pane"
          onKeyDown={onKeyDown}
          onDragOver={(event) => {
            if (!event.dataTransfer.types.includes(blockDrag) || locked) return;
            event.preventDefault();
            event.dataTransfer.dropEffect = "copy";
          }}
          onDrop={onDrop}
        >
          <ReactFlow
            nodes={nodes}
            edges={edges}
            nodeTypes={nodeTypes}
            edgeTypes={edgeTypes}
            onNodesChange={onNodesChange}
            onEdgesChange={(changes) => {
              const next = new Set(lines);
              for (const change of changes.getByType("select"))
                if (change.selected) next.add(change.id);
                else next.delete(change.id);
              setLines([...next]);
            }}
            onConnect={(line) =>
              editor.change((now) =>
                connect(now, {
                  source: line.source,
                  target: line.target,
                  sourceHandle: line.sourceHandle ?? "source",
                }),
              )
            }
            isValidConnection={(line) =>
              mayConnect(workflow, {
                source: line.source,
                target: line.target,
                sourceHandle: line.sourceHandle ?? "source",
              })
            }
            onNodeDragStop={(_, __, moved) =>
              editor.change((now) =>
                dropBlocks(
                  now,
                  moved.map(({ id, position }) => ({ id, position })),
                ),
              )
            }
            onNodeContextMenu={(_, node) => {
              setTarget(node.id);
              if (!selected.includes(node.id)) editor.select([node.id]);
            }}
            onPaneContextMenu={() => setTarget("")}
            nodesDraggable={!locked}
            nodesConnectable={!locked}
            panOnDrag={hand ? true : [1]}
            selectionOnDrag={!hand}
            selectionMode={SelectionMode.Partial}
            panOnScroll
            deleteKeyCode={null}
            connectionRadius={32}
            minZoom={0.1}
            maxZoom={2}
            fitView
            fitViewOptions={{ padding: 40, maxZoom: 1 }}
            proOptions={{ hideAttribution: true }}
          >
            <Background gap={24} size={1.5} color="var(--color-charcoal-border)" />
            <Panel position="bottom-left">
              <Bar hand={hand} onHand={setHand} />
            </Panel>
          </ReactFlow>
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent>
        {block ? (
          <>
            {block.type === "note" ? null : (
              <>
                <MenuItem
                  icon={Play}
                  label={isTrigger(block.type) ? "Run" : "Run up to here"}
                  onSelect={() =>
                    void editor.run(
                      isTrigger(block.type) ? { from: block.id } : { until: block.id },
                    )
                  }
                />
                <MenuItem
                  icon={Power}
                  label={block.enabled ? "Turn off" : "Turn on"}
                  onSelect={() =>
                    editor.change((now) => changeBlock(now, block.id, { enabled: !block.enabled }))
                  }
                />
                <MenuSeparator />
              </>
            )}
            <MenuItem icon={Copy} label="Copy" shortcut="⌘C" onSelect={editor.copySelected} />
            <MenuItem
              icon={LayoutGrid}
              label="Duplicate"
              shortcut="⌘D"
              onSelect={() => editor.duplicate(selected)}
            />
            <MenuItem icon={Trash2} label="Delete" danger disabled={locked} onSelect={remove} />
          </>
        ) : (
          <>
            <MenuItem icon={Undo2} label="Undo" shortcut="⌘Z" onSelect={editor.undo} />
            <MenuItem icon={Redo2} label="Redo" shortcut="⇧⌘Z" onSelect={editor.redo} />
            <MenuSeparator />
            <MenuItem icon={ClipboardPaste} label="Paste" shortcut="⌘V" onSelect={editor.paste} />
            <MenuItem icon={LayoutGrid} label="Tidy up" onSelect={() => editor.change(tidy)} />
          </>
        )}
      </ContextMenuContent>
    </ContextMenu>
  );
}
