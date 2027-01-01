import { Check } from "lucide-react";
import { useEffect } from "react";
import { ENGINE_NAMES, type EngineId } from "@features/agents/engine-config/channels";
import { AgentLogo, glyphSize, PaneLoading, Surface, Text } from "@misty-ui/desktop";
import { useEngineReadiness } from "./engineReadiness";
import { EngineNextStep } from "./EngineNextStep";

export { type EngineSetupState } from "./engineReadiness";
import type { EngineSetupState } from "./engineReadiness";

export function EngineSetupRow({
  engine,
  onState,
}: {
  engine: EngineId;
  onState(engine: EngineId, state: EngineSetupState): void;
}) {
  const { view, state } = useEngineReadiness(engine);
  const name = ENGINE_NAMES[engine];
  useEffect(() => onState(engine, state), [engine, state, onState]);
  return (
    <Surface as="li" tone="none" radius="lg" className="flex min-h-12 items-center gap-3 px-4 py-2">
      <Text bare tone="bright" className="flex size-5 shrink-0 items-center justify-center">
        <AgentLogo agent={engine} name={name} size={glyphSize.leading} />
      </Text>
      <Text bare size="control" weight="medium" tone="bright" full className="min-w-0 flex-1">
        {name}
      </Text>
      {state === "checking" ? (
        <PaneLoading
          label={`Checking ${name}`}
          what="the check"
          row
          onRetry={view.refresh}
          className="shrink-0"
        />
      ) : state === "ready" ? (
        <Text
          bare
          size="control"
          tone="muted"
          className="inline-flex h-8 shrink-0 items-center gap-1.5 px-2"
        >
          <Check aria-hidden="true" />
          {engine === "gemini" ? "Installed" : "Ready"}
        </Text>
      ) : null}
      <EngineNextStep engine={engine} view={view} state={state} />
    </Surface>
  );
}
