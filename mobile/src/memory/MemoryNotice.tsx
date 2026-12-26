import { PassingNotice } from "@misty/ui-native";
import { useMemory } from "@/model/memory_store";

/** What just happened to a memory, with Undo. */
export function MemoryNotice() {
  const { told, tell, change } = useMemory();
  if (!told) return null;
  const { undo } = told;
  return (
    <PassingNotice
      key={told.message}
      message={told.message}
      tone={told.tone}
      action={undo ? { label: "Undo", onPress: () => void change(undo, { message: "Put back" }) } : undefined}
      goesAfter={7000}
      onClose={() => tell(undefined)}
    />
  );
}
