import { SearchablePicker } from "@misty/ui";
import { useList } from "./workflow_lists";

/** Which of the person's agents answers. */
export function AgentPicker({ value, onChange }: { value: string; onChange(value: string): void }) {
  const agents = useList("agents").items ?? [];
  return (
    <SearchablePicker
      label="Agent"
      size="sm"
      value={value || (agents[0]?.id ?? "")}
      searchLabel="Search agents"
      emptyLabel="No agent is signed in"
      options={agents.map(({ id, name }) => ({ value: id, label: name }))}
      onPick={onChange}
    />
  );
}
