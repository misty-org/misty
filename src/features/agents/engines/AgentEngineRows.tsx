import { useEffect, useState } from "react";
import { Input, Mark, OptionSelect, SettingsRow } from "@misty/ui";
import { listEngineModels, mistyEngine, useEnginesList, type EngineModel } from "./engines_api";

export function AgentEngineRows(props: {
  engine: string;
  model: string;
  locked?: boolean;
  onEngine(engine: string): void;
  onModel(model: string): void;
}) {
  const engines = useEnginesList().data ?? [];
  const engine = props.engine || mistyEngine;
  const [models, setModels] = useState<{ engine: string; list: EngineModel[] }>({
    engine: "",
    list: [],
  });
  useEffect(() => {
    if (engine === mistyEngine) return;
    let live = true;
    void listEngineModels(engine)
      .then((list) => live && setModels({ engine, list }))
      .catch(() => live && setModels({ engine, list: [] }));
    return () => {
      live = false;
    };
  }, [engine]);
  const offered = models.engine === engine ? models.list : [];
  const modelOptions = [
    { value: "", label: "The engine's default" },
    ...offered.map((model) => ({ value: model.id, label: model.label })),
  ];
  if (props.model && !offered.some((model) => model.id === props.model))
    modelOptions.push({ value: props.model, label: props.model });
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
    <>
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
      {engine !== mistyEngine ? (
        <SettingsRow label="Model">
          {offered.length ? (
            <OptionSelect
              aria-label="Model"
              className="w-56"
              value={props.model}
              options={modelOptions}
              disabled={props.locked}
              onValueChange={props.onModel}
            />
          ) : (
            <Input
              aria-label="Model"
              className="w-56"
              maxLength={200}
              placeholder="The engine's default"
              value={props.model}
              readOnly={props.locked}
              onChange={(event) => props.onModel(event.target.value)}
            />
          )}
        </SettingsRow>
      ) : null}
    </>
  );
}
