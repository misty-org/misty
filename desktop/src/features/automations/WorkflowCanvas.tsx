import "@xyflow/react/dist/base.css";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Hand, Maximize, MousePointer2, Plus, Redo2, Undo2 } from "lucide-react";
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
  ContextMenuTrigger,
  IconButton,
  RenameItemDialog,
  ShortcutsDialog,
  Surface,
} from "@misty-ui/desktop";
import { isTrigger, type Workflow } from "@misty/agent-kit/workflows";
import { BlockPicker } from "./BlockPicker";
import { CanvasFind } from "./CanvasFind";
import { CanvasMenu } from "./CanvasMenu";
import { canvasShortcuts } from "./canvasShortcuts";
import { BlockCard, cardOf, ContainerCard, NoteCard, type BlockNode } from "./WorkflowBlockCard";
import { WorkflowEdge } from "./WorkflowEdge";
import { useEditor, useEditorState, useWorkflow } from "./workflowEditor";
import {
  addAfter,
  addAt,
  addBlock,
  blockWidth,
  connect,
  containerAt,
  dropBlocks,
  mayConnect,
  nudge,
  placeOf,
  renameBlock,
} from "./workflowGraph";
import { tidy } from "./tidyWorkflow";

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
  const locked = useEditorState((state) => Boolean(state.workflow?.locked));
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
        label="Add a block"
        shortcut="A"
        disabled={locked}
        onClick={() => editor.startAdding({})}
      >
        <Plus />
      </IconButton>
      <IconButton
        label={hand ? "Select with a drag" : "Move with a drag"}
        shortcut={hand ? "V" : "H"}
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
        shortcut="⇧1"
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
  const [renaming, setRenaming] = useState("");
  const [finding, setFinding] = useState(false);
  const [shortcuts, setShortcuts] = useState(false);
  const adding = useEditorState((state) => state.adding);
  // Where the pointer was last, so a block that is added or a menu that opened lands there.
  const pointer = useRef<{ x: number; y: number } | null>(null);
  const menuAt = useRef<{ x: number; y: number } | null>(null);
  const frame = useRef<HTMLDivElement>(null);
  const { screenToFlowPosition, flowToScreenPosition, fitView, getZoom, setCenter } =
    useReactFlow();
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

  const fit = (ids?: readonly string[]) =>
    void fitView({
      duration: 200,
      padding: 40,
      maxZoom: 1,
      ...(ids?.length ? { nodes: ids.map((id) => ({ id })) } : {}),
    });
  const showBlock = (id: string) => {
    const { x, y } = placeOf(workflowRef.current, id);
    void setCenter(x + blockWidth / 2, y + 60, { duration: 200, zoom: Math.max(getZoom(), 0.7) });
  };
  const tidyUp = () => {
    editor.change(tidy);
    // The blocks have to be drawn in their new places first.
    setTimeout(() => fit(), 50);
  };
  const addHere = (where = pointer.current) => {
    const box = frame.current?.getBoundingClientRect();
    const at = where ?? (box && { x: box.left + box.width / 2, y: box.top + 120 });
    editor.startAdding(at ? { at: screenToFlowPosition(at) } : {});
  };
  const rename = (id: string | undefined) => {
    if (id && !locked && !workflow.blocks[id]?.locked) setRenaming(id);
  };

  const commands: Record<string, () => void> = {
    z: editor.undo,
    c: editor.copySelected,
    x: editor.cutSelected,
    v: editor.paste,
    d: () => editor.duplicate(selected),
    a: () => editor.select(Object.keys(workflow.blocks)),
    f: () => setFinding(true),
    enter: editor.runOrStop,
  };
  const shifted: Record<string, () => void> = { z: editor.redo, f: () => fit() };
  const letters: Record<string, () => void> = {
    delete: remove,
    backspace: remove,
    escape: () => {
      setLines([]);
      editor.select([]);
    },
    f2: () => rename(selected.at(-1)),
    a: () => addHere(),
    e: () => editor.setBlocks(selected, "enabled"),
    l: () => editor.setBlocks(selected, "locked"),
    h: () => setHand(true),
    v: () => setHand(false),
    "?": () => setShortcuts(true),
  };
  const moves: Record<string, { x: number; y: number }> = {
    arrowup: { x: 0, y: -1 },
    arrowdown: { x: 0, y: 1 },
    arrowleft: { x: -1, y: 0 },
    arrowright: { x: 1, y: 0 },
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    const at = event.target as HTMLElement;
    if (at.closest("input, textarea, [contenteditable=true], [role=dialog], [role=menu]")) return;
    if (event.altKey) return;
    const key = event.key.toLowerCase();
    const command = event.metaKey || event.ctrlKey;
    let act: (() => void) | undefined;
    if (command) act = (event.shiftKey ? shifted : commands)[key];
    else if (event.shiftKey && event.code === "Digit1") act = () => fit();
    else if (event.shiftKey && event.code === "Digit2") act = () => fit(selected);
    else if (event.shiftKey && key === "l") act = tidyUp;
    else if (moves[key]) {
      const by = moves[key];
      const far = event.shiftKey ? 24 : 4;
      if (selected.length)
        act = () =>
          editor.change((now) => nudge(now, selected, { x: by.x * far, y: by.y * far }), "nudge");
    } else if (!event.shiftKey || key === "?") act = letters[key];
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

  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <div
            ref={frame}
            data-testid="workflow-canvas"
            // It takes focus from a click, so its keys work without a block being selected.
            tabIndex={-1}
            className="relative min-h-0 min-w-0 flex-1 bg-pane outline-none"
            onPointerDownCapture={(event) => {
              pointer.current = { x: event.clientX, y: event.clientY };
              if (!event.currentTarget.contains(document.activeElement))
                event.currentTarget.focus({ preventScroll: true });
            }}
            onPointerMove={(event) => {
              pointer.current = { x: event.clientX, y: event.clientY };
            }}
            onPointerLeave={() => {
              pointer.current = null;
            }}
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
              onConnectEnd={(event, { fromHandle, toNode }) => {
                // A line let go over nothing asks which block it leads to.
                if (locked || toNode || fromHandle?.type !== "source") return;
                const end = "changedTouches" in event ? event.changedTouches[0] : event;
                if (!end) return;
                editor.startAdding({
                  at: screenToFlowPosition({ x: end.clientX, y: end.clientY }),
                  after: { source: fromHandle.nodeId, sourceHandle: fromHandle.id ?? "source" },
                });
              }}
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
              onPaneContextMenu={(event) => {
                menuAt.current = { x: event.clientX, y: event.clientY };
                setTarget("");
              }}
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
            {finding ? (
              <CanvasFind
                onShow={showBlock}
                onClose={() => {
                  setFinding(false);
                  frame.current?.focus({ preventScroll: true });
                }}
              />
            ) : null}
          </div>
        </ContextMenuTrigger>
        <CanvasMenu
          target={target}
          onRename={rename}
          onRemove={remove}
          onAdd={() => addHere(menuAt.current)}
          onFind={() => setFinding(true)}
          onTidy={tidyUp}
          onFit={() => fit()}
          onShortcuts={() => setShortcuts(true)}
        />
      </ContextMenu>
      {adding ? (
        <BlockPicker
          after={Boolean(adding.after || adding.edge)}
          onClose={() => editor.startAdding(null)}
          onPick={({ type, name }) =>
            editor.change((now) => {
              const last = editor.store.getState().selected.at(-1);
              const made =
                adding.at || adding.after || adding.edge
                  ? addAt(now, { type, name }, adding)
                  : addAfter(now, { type, name }, last);
              requestAnimationFrame(() => editor.select([made.id], "editor"));
              return made.workflow;
            })
          }
        />
      ) : null}
      {renaming && workflow.blocks[renaming] ? (
        <RenameItemDialog
          key={renaming}
          title="Rename block"
          initialName={workflow.blocks[renaming].name}
          onConfirm={async (name) => editor.change((now) => renameBlock(now, renaming, name))}
          onClose={() => setRenaming("")}
        />
      ) : null}
      {shortcuts ? (
        <ShortcutsDialog groups={canvasShortcuts} onClose={() => setShortcuts(false)} />
      ) : null}
    </>
  );
}
