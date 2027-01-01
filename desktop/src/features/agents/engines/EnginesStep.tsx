import { useState } from "react";
import { OFFERED_ENGINES, type EngineId } from "@features/agents/engine-config/channels";
import { DisclosureButton, ListCard } from "@misty-ui/desktop";
import { EngineSetupRow, type EngineSetupState } from "./EngineSetupRow";

const FEATURED_ENGINES: readonly EngineId[] = ["claude", "codex", "agy"];
const OTHER_ENGINES = OFFERED_ENGINES.filter((engine) => !FEATURED_ENGINES.includes(engine));

export function EnginesStep({
  onState,
}: {
  onState(engine: EngineId, state: EngineSetupState): void;
}) {
  const [more, setMore] = useState(false);
  const row = (engine: EngineId) => (
    <EngineSetupRow key={engine} engine={engine} onState={onState} />
  );
  return (
    <div className="grid gap-2">
      <ListCard aria-label="Engines">{FEATURED_ENGINES.map(row)}</ListCard>
      {OTHER_ENGINES.length > 0 ? (
        <DisclosureButton open={more} onClick={() => setMore((open) => !open)}>
          {more ? "Fewer engines" : "Add more engines"}
        </DisclosureButton>
      ) : null}
      {more && OTHER_ENGINES.length > 0 ? (
        <ListCard aria-label="More engines">{OTHER_ENGINES.map(row)}</ListCard>
      ) : null}
    </div>
  );
}
