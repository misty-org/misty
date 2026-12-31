import { AgentLogo, SearchablePicker } from "@misty-ui/desktop";
import { useList } from "./workflowLists";

/** Which of the person's agents answers. */
export function AgentPicker({ value, onChange }: { value: string; onChange(value: string): void }) {
  const agents = useList("agents").items ?? [];
  const chosen = agents.find(({ id }) => id === value) ?? (value ? undefined : agents[0]);
  return (
    <SearchablePicker
      label="Agent"
      size="sm"
      value={value || (agents[0]?.id ?? "")}
      icon={chosen ? <AgentLogo agent={chosen.id} name={chosen.name} /> : undefined}
      searchLabel="Search agents"
      emptyLabel="No agent is signed in"
      options={agents.map(({ id, name }) => ({
        value: id,
        label: name,
        icon: <AgentLogo agent={id} name={name} />,
      }))}
      onPick={onChange}
    />
  );
}
