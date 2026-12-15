import { Plus } from "lucide-react";
import { Field, SearchablePicker, Text } from "@misty/ui";
import type { SpaceAgent } from "@/features/agents";

export function ChannelAgentField(props: {
  agents: SpaceAgent[] | undefined;
  value: string;
  making: boolean;
  canMake: boolean;
  shared: boolean;
  me?: string;
  error: string;
  onPick(agent: SpaceAgent): void;
  onMake(): void;
}) {
  const listed = props.agents?.filter(
    (agent) =>
      !agent.main &&
      (!props.shared || agent.visibility === "public" || agent.owner_user_id === props.me),
  );
  const picked = props.making ? undefined : listed?.find((agent) => agent.agent_id === props.value);
  const goesPublic = Boolean(
    props.shared && picked && picked.visibility === "private" && picked.owner_user_id === props.me,
  );
  return (
    <div className="grid gap-1.5">
      <Field label="Agent" error={props.error}>
        <SearchablePicker
          label="Agent"
          variant="field"
          value={picked?.agent_id ?? null}
          placeholder={props.making ? "New agent" : "Pick an agent"}
          options={listed?.map((agent) => ({ value: agent.agent_id, label: agent.agent_name }))}
          searchLabel="Search agents"
          emptyLabel="No agents match"
          onPick={(value) => {
            const agent = listed?.find((item) => item.agent_id === value);
            if (agent) props.onPick(agent);
          }}
          actions={
            props.canMake ? [{ icon: Plus, label: "New agent", onSelect: props.onMake }] : []
          }
        />
      </Field>
      {goesPublic ? (
        <Text bare size="meta" tone="muted" wrap>
          {`${picked!.agent_name} becomes visible to everyone in the Space.`}
        </Text>
      ) : null}
    </div>
  );
}
