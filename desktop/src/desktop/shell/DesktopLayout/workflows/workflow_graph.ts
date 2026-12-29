import dagre from "@dagrejs/dagre";
import {
  coreBlock,
  isContainer,
  isTrigger,
  renameReferences,
  type Block,
  type Edge,
  type Workflow,
} from "@misty/workflows";

export const blockWidth = 256;
export const containerSize = { width: 560, height: 280 };

export const newId = () => crypto.randomUUID().replaceAll("-", "").slice(0, 16);

export interface Way {
  /** The edge's `sourceHandle`. */
  id: string;
  label: string;
}

/** The ways out of a block that has more than one. */
export function waysOut(block: Block): Way[] {
  const rows = (key: string) => (block.values[key] as Record<string, string>[] | undefined) ?? [];
  if (block.type === "condition")
    return rows("conditions").map((row, index, all) => ({
      id: `condition-${row.id}`,
      label:
        index === all.length - 1 && !row.check?.trim()
          ? "Otherwise"
          : row.check?.trim() || (index ? "Else if" : "If"),
    }));
  if (block.type === "router")
    return rows("routes").map((row, index) => ({
      id: `route-${row.id}`,
      label: row.title?.trim() || `Route ${index + 1}`,
    }));
  if (block.type === "response" || block.type === "note") return [];
  return [{ id: isContainer(block.type) ? "after" : "source", label: "" }];
}

/** What a new block starts with, for the fields that hold a list. */
function firstValues(type: string): Record<string, unknown> {
  if (type === "condition")
    return {
      conditions: [
        { id: newId(), check: "" },
        { id: newId(), check: "" },
      ],
    };
  if (type === "router") return { routes: [{ id: newId(), title: "", text: "" }] };
  if (type === "agent")
    return {
      messages: [
        { role: "system", content: "" },
        { role: "user", content: "" },
      ],
    };
  if (type === "schedule")
    return {
      schedule: {
        cron: "0 9 * * 1-5",
        timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
      },
    };
  return {};
}

export function freeName(workflow: Workflow, wanted: string): string {
  const taken = new Set(Object.values(workflow.blocks).map((block) => block.name.toLowerCase()));
  if (!taken.has(wanted.toLowerCase())) return wanted;
  let number = 2;
  while (taken.has(`${wanted} ${number}`.toLowerCase())) number += 1;
  return `${wanted} ${number}`;
}

export function emptyWorkflow(name: string, folderId: string | null = null): Workflow {
  const start = newId();
  return {
    id: newId(),
    name,
    description: "",
    folderId,
    blocks: {
      [start]: {
        id: start,
        type: "start",
        name: "Start",
        position: { x: 80, y: 160 },
        values: {},
        enabled: true,
      },
    },
    edges: [],
    variables: [],
    locked: false,
    createdAt: 0,
    updatedAt: 0,
  };
}

export interface NewBlock {
  type: string;
  name: string;
  position: { x: number; y: number };
  parentId?: string;
  values?: Record<string, unknown>;
}

export function addBlock(workflow: Workflow, made: NewBlock): { workflow: Workflow; id: string } {
  const id = newId();
  const block: Block = {
    id,
    type: made.type,
    name: freeName(workflow, made.name),
    position: made.position,
    values: { ...firstValues(made.type), ...made.values },
    enabled: true,
    ...(made.parentId ? { parentId: made.parentId } : {}),
    ...(isContainer(made.type) ? { size: containerSize } : {}),
  };
  return { workflow: { ...workflow, blocks: { ...workflow.blocks, [id]: block } }, id };
}

/** These blocks and everything standing in the loops among them. */
export function withInside(workflow: Workflow, ids: readonly string[]): Set<string> {
  const all = new Set(ids);
  let before = 0;
  while (all.size !== before) {
    before = all.size;
    for (const block of Object.values(workflow.blocks))
      if (block.parentId && all.has(block.parentId)) all.add(block.id);
  }
  return all;
}

export function removeBlocks(workflow: Workflow, ids: readonly string[]): Workflow {
  const gone = withInside(workflow, ids);
  for (const id of gone) if (workflow.blocks[id]?.locked) gone.delete(id);
  return {
    ...workflow,
    blocks: Object.fromEntries(Object.entries(workflow.blocks).filter(([id]) => !gone.has(id))),
    edges: workflow.edges.filter((edge) => !gone.has(edge.source) && !gone.has(edge.target)),
  };
}

/** Whether a line may be drawn: within one level, never back into its own path. */
export function mayConnect(workflow: Workflow, line: Omit<Edge, "id">): boolean {
  const from = workflow.blocks[line.source];
  const to = workflow.blocks[line.target];
  if (!from || !to || from.id === to.id || isTrigger(to.type)) return false;
  if (from.type === "note" || to.type === "note") return false;
  const level = line.sourceHandle === "inside" ? from.id : from.parentId;
  if (level !== to.parentId) return false;
  if (line.sourceHandle === "inside") return true;
  const next = [to.id];
  const seen = new Set<string>();
  while (next.length) {
    const id = next.pop()!;
    if (id === from.id) return false;
    if (seen.has(id)) continue;
    seen.add(id);
    for (const edge of workflow.edges)
      if (edge.source === id && edge.sourceHandle !== "inside") next.push(edge.target);
  }
  return true;
}

export function connect(workflow: Workflow, line: Omit<Edge, "id">): Workflow {
  if (!mayConnect(workflow, line)) return workflow;
  const same = workflow.edges.some(
    (edge) =>
      edge.source === line.source &&
      edge.target === line.target &&
      edge.sourceHandle === line.sourceHandle,
  );
  if (same) return workflow;
  return { ...workflow, edges: [...workflow.edges, { ...line, id: newId() }] };
}

export function changeBlock(
  workflow: Workflow,
  id: string,
  change: Partial<Omit<Block, "id" | "type">>,
): Workflow {
  const block = workflow.blocks[id];
  if (!block) return workflow;
  const next = { ...block, ...change };
  const changed = { ...workflow, blocks: { ...workflow.blocks, [id]: next } };
  // A line from a way out that is gone goes with it.
  const ways = new Set([...waysOut(next).map((way) => way.id), "error", "inside"]);
  return {
    ...changed,
    edges: changed.edges.filter((edge) => edge.source !== id || ways.has(edge.sourceHandle)),
  };
}

export function renameBlock(workflow: Workflow, id: string, name: string): Workflow {
  const block = workflow.blocks[id];
  const wanted = name.trim();
  if (!block || !wanted || wanted === block.name) return workflow;
  const others = { ...workflow, blocks: { ...workflow.blocks } };
  delete others.blocks[id];
  const free = freeName(others, wanted);
  return changeBlock(renameReferences(workflow, block.name, free), id, { name: free });
}

/** Puts copies of blocks and the lines between them into a workflow, a little to the side. */
export function addCopies(
  workflow: Workflow,
  copied: { blocks: Block[]; edges: Edge[] },
  shift = 40,
): { workflow: Workflow; ids: string[] } {
  const ids = new Map(copied.blocks.map((block) => [block.id, newId()]));
  let next = workflow;
  for (const block of copied.blocks) {
    if (
      block.type === "start" &&
      Object.values(next.blocks).some((each) => each.type === "start")
    ) {
      ids.delete(block.id);
      continue;
    }
    const id = ids.get(block.id)!;
    const parentId = block.parentId
      ? (ids.get(block.parentId) ?? (workflow.blocks[block.parentId] ? block.parentId : undefined))
      : undefined;
    const moves = !block.parentId || !ids.has(block.parentId);
    const copy: Block = {
      ...structuredClone(block),
      id,
      name: freeName(next, block.name),
      position: moves
        ? { x: block.position.x + shift, y: block.position.y + shift }
        : block.position,
      locked: false,
    };
    if (parentId) copy.parentId = parentId;
    else delete copy.parentId;
    next = { ...next, blocks: { ...next.blocks, [id]: copy } };
  }
  const edges = copied.edges
    .filter((edge) => ids.has(edge.source) && ids.has(edge.target))
    .map((edge) => ({
      ...edge,
      id: newId(),
      source: ids.get(edge.source)!,
      target: ids.get(edge.target)!,
    }));
  return { workflow: { ...next, edges: [...next.edges, ...edges] }, ids: [...ids.values()] };
}

/** How tall a block's card is, near enough to lay blocks out by. */
export function blockHeight(block: Block): number {
  if (isContainer(block.type)) return block.size?.height ?? containerSize.height;
  if (block.type === "note") return 120;
  return 60 + Math.max(0, waysOut(block).length - 1) * 28 + 44;
}

const widthOf = (block: Block) =>
  isContainer(block.type) ? (block.size?.width ?? containerSize.width) : blockWidth;

/** Lays the blocks out from left to right, the insides of loops first so each fits its own. */
export function tidy(workflow: Workflow): Workflow {
  const blocks = { ...workflow.blocks };
  const level = (parent: string | undefined): { width: number; height: number } => {
    const here = Object.values(blocks).filter(
      (block) => block.parentId === parent && block.type !== "note",
    );
    for (const block of here)
      if (isContainer(block.type)) {
        const inner = level(block.id);
        blocks[block.id] = {
          ...block,
          size: {
            width: Math.max(containerSize.width, inner.width + 120),
            height: Math.max(containerSize.height, inner.height + 110),
          },
        };
      }
    if (!here.length) return { width: 0, height: 0 };
    const graph = new dagre.graphlib.Graph();
    graph.setGraph({ rankdir: "LR", nodesep: 40, ranksep: 90 });
    graph.setDefaultEdgeLabel(() => ({}));
    for (const { id } of here)
      graph.setNode(id, { width: widthOf(blocks[id]!), height: blockHeight(blocks[id]!) });
    for (const edge of workflow.edges)
      if (graph.hasNode(edge.source) && graph.hasNode(edge.target))
        graph.setEdge(edge.source, edge.target);
    dagre.layout(graph);
    const shift = parent ? { x: 100, y: 70 } : { x: 80, y: 80 };
    for (const { id } of here) {
      const at = graph.node(id);
      blocks[id] = {
        ...blocks[id]!,
        position: {
          x: Math.round(at.x - at.width / 2 + shift.x),
          y: Math.round(at.y - at.height / 2 + shift.y),
        },
      };
    }
    const size = graph.graph();
    return { width: size.width ?? 0, height: size.height ?? 0 };
  };
  level(undefined);
  return { ...workflow, blocks };
}

/** A workflow someone chose or an agent wrote, with everything it needs, or why it can't be used. */
export function asWorkflow(value: unknown, base: Workflow): Workflow {
  const given = value as Partial<Workflow> | null;
  if (!given || typeof given !== "object" || !given.blocks || typeof given.blocks !== "object")
    throw new Error("That isn't a workflow.");
  const blocks: Record<string, Block> = {};
  for (const [id, block] of Object.entries(given.blocks)) {
    if (!block || typeof block.type !== "string") throw new Error("One of its blocks has no type.");
    const size = block.size;
    blocks[id] = {
      id,
      type: block.type,
      name: String(block.name || coreBlock(block.type)?.name || block.type),
      position: {
        x: Number(block.position?.x) || 0,
        y: Number(block.position?.y) || 0,
      },
      values: block.values && typeof block.values === "object" ? block.values : {},
      enabled: block.enabled !== false,
      ...(block.locked ? { locked: true } : {}),
      ...(block.parentId && given.blocks[block.parentId] ? { parentId: block.parentId } : {}),
      ...(isContainer(block.type) ? { size: size ?? containerSize } : {}),
      ...(block.retry ? { retry: block.retry } : {}),
    };
  }
  let made: Workflow = {
    ...base,
    name: String(given.name || base.name),
    description: String(given.description ?? base.description),
    blocks,
    edges: [],
    variables: Array.isArray(given.variables)
      ? given.variables.map((variable) => ({ ...variable, id: variable.id || newId() }))
      : [],
  };
  for (const edge of Array.isArray(given.edges) ? given.edges : [])
    made = connect(made, {
      source: String(edge.source),
      target: String(edge.target),
      sourceHandle: String(
        edge.sourceHandle || (isContainer(blocks[edge.source]?.type ?? "") ? "after" : "source"),
      ),
    });
  return made;
}

/** Where a block is on the whole canvas; one in a loop is kept relative to the loop. */
export function placeOf(workflow: Workflow, id: string): { x: number; y: number } {
  const at = { x: 0, y: 0 };
  for (let block = workflow.blocks[id]; block; block = workflow.blocks[block.parentId ?? ""]) {
    at.x += block.position.x;
    at.y += block.position.y;
  }
  return at;
}

/** The innermost loop at a point, other than one of `not`. */
export function containerAt(
  workflow: Workflow,
  point: { x: number; y: number },
  not: ReadonlySet<string> = new Set(),
): string | undefined {
  const depth = (block: Block): number =>
    block.parentId ? 1 + depth(workflow.blocks[block.parentId]!) : 0;
  return Object.values(workflow.blocks)
    .filter((block) => {
      if (!isContainer(block.type) || not.has(block.id)) return false;
      const at = placeOf(workflow, block.id);
      const { width, height } = block.size ?? containerSize;
      return point.x > at.x && point.x < at.x + width && point.y > at.y && point.y < at.y + height;
    })
    .sort((a, b) => depth(b) - depth(a))[0]?.id;
}

/** Moves blocks to where they were dropped, into or out of a loop. Lines that would cross its edge go. */
export function dropBlocks(
  workflow: Workflow,
  moved: readonly { id: string; position: { x: number; y: number } }[],
): Workflow {
  const blocks = { ...workflow.blocks };
  for (const { id, position } of moved) if (blocks[id]) blocks[id] = { ...blocks[id]!, position };
  let next: Workflow = { ...workflow, blocks };
  const ids = new Set(moved.map(({ id }) => id));
  for (const { id } of moved) {
    const block = next.blocks[id];
    if (!block || isTrigger(block.type) || (block.parentId && ids.has(block.parentId))) continue;
    const at = placeOf(next, id);
    const middle = { x: at.x + widthOf(block) / 2, y: at.y + Math.min(blockHeight(block), 60) / 2 };
    const parentId = containerAt(next, middle, withInside(next, [id]));
    if (parentId === block.parentId) continue;
    const origin = parentId ? placeOf(next, parentId) : { x: 0, y: 0 };
    const put: Block = { ...block, position: { x: at.x - origin.x, y: at.y - origin.y } };
    if (parentId) put.parentId = parentId;
    else delete put.parentId;
    next = { ...next, blocks: { ...next.blocks, [id]: put } };
  }
  return {
    ...next,
    edges: next.edges.filter((edge) => {
      const from = next.blocks[edge.source];
      const to = next.blocks[edge.target];
      const level = edge.sourceHandle === "inside" ? from?.id : from?.parentId;
      return from && to && level === to.parentId;
    }),
  };
}

/** Adds a block after another one, or in a free place, and joins them. */
export function addAfter(
  workflow: Workflow,
  made: { type: string; name: string; values?: Record<string, unknown> },
  after: string | undefined,
): { workflow: Workflow; id: string } {
  const before = after ? workflow.blocks[after] : undefined;
  if (!before || isTrigger(made.type) || made.type === "note" || before.type === "note") {
    const all = Object.values(workflow.blocks).filter((block) => !block.parentId);
    const low = Math.max(0, ...all.map((block) => block.position.y + blockHeight(block)));
    const left = Math.min(80, ...all.map((block) => block.position.x));
    return addBlock(workflow, { ...made, position: { x: left, y: low + 40 } });
  }
  const taken = workflow.edges.filter((edge) => edge.source === before.id);
  const way =
    waysOut(before).find((each) => !taken.some((edge) => edge.sourceHandle === each.id)) ??
    waysOut(before)[0];
  const position = {
    x: before.position.x + widthOf(before) + 90,
    y: before.position.y + taken.length * 140,
  };
  const added = addBlock(workflow, { ...made, position, parentId: before.parentId });
  if (!way) return added;
  return {
    id: added.id,
    workflow: connect(added.workflow, {
      source: before.id,
      sourceHandle: way.id,
      target: added.id,
    }),
  };
}
