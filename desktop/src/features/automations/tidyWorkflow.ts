import dagre from "@dagrejs/dagre";
import { isContainer, type Workflow } from "@misty/agent-kit/workflows";
import { blockHeight, containerSize, widthOf } from "./workflowGraph";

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
