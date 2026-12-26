import type { BrainNode } from "@misty/work/memory/memory_brain";
import { GroupRow, MemoryDot, RowGroup } from "@misty/ui-native";
import { agoText } from "@/account/words";

/** Memories in a list, each marked as its dot in the brain is. */
export function MemoryRows({ nodes, onOpen }: { nodes: readonly BrainNode[]; onOpen: (id: string) => void }) {
  return (
    <RowGroup>
      {nodes.map((node) => (
        <GroupRow
          key={node.id}
          label={node.label}
          lines={2}
          face={<MemoryDot part={node.part} own={node.own} />}
          value={node.part === "past" ? agoText(node.at) : undefined}
          onPress={() => onOpen(node.id)}
        />
      ))}
    </RowGroup>
  );
}
