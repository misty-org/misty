import { ListRow, MemoryDot } from "@misty/ui";
import type { BrainNode } from "@misty/work/memory/memory_brain";

/** One memory in a list, marked as its dot in the graph is. */
export function MemoryRow({ node, onOpen }: { node: BrainNode; onOpen: (id: string) => void }) {
  return (
    <ListRow
      label={node.label}
      leading={<MemoryDot part={node.part} own={node.own} />}
      state={node.part === "past" ? { kind: "time", at: node.at } : { kind: "none" }}
      onOpen={() => onOpen(node.id)}
    />
  );
}
