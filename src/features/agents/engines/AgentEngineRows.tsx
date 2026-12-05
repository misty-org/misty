import { Mark, OptionSelect, SettingsRow } from "@misty/ui";
import { mistyEngine, useEnginesList } from "./engines_api";

export function AgentEngineRows(props: {
  engine: string;
  locked?: boolean;
  onEngine(engine: string): void;
}) {
  const engines = useEnginesList().data ?? [];
  const engine = props.engine || mistyEngine;
  const options = [
    ...engines.map((item) => ({
      value: item.id,
      label: item.installed ? item.name : `${item.name} (not installed)`,
      icon: <Mark of={`engine:${item.id}`} label={item.name} size={16} aria-hidden />,
    })),
  ];
  if (!options.some((option) => option.value === engine))
    options.push({
      value: engine,
      label: engine,
      icon: <Mark of={`engine:${engine}`} size={16} />,
    });
  return (
    <SettingsRow label="Engine">
      <OptionSelect
        aria-label="Engine"
        className="w-56"
        value={engine}
        options={options}
        disabled={props.locked}
        onValueChange={props.onEngine}
      />
    </SettingsRow>
  );
}
