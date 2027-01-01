import { useState } from "react";
import { OFFERED_ENGINES, type EngineId } from "@features/agents/engine-config/channels";
import { DisclosureButton, ListCard } from "@misty-ui/desktop";
import { EngineSetupRow, type EngineSetupState } from "./EngineSetupRow";

const FEATURED_ENGINES: readonly EngineId[] = ["claude", "codex", "agy"];
const otherEngines = (first: readonly EngineId[]) =>
  OFFERED_ENGINES.filter((engine) => !first.includes(engine));

export function EnginesStep({
  onState,
  first = FEATURED_ENGINES,
}: {
  onState(engine: EngineId, state: EngineSetupState): void;
  first?: readonly EngineId[];
}) {
  const [more, setMore] = useState(false);
  const row = (engine: EngineId) => (
    <EngineSetupRow key={engine} engine={engine} onState={onState} />
  );
  const rest = otherEngines(first);
  return (
    <div className="grid gap-2">
      <ListCard aria-label="Engines">{first.map(row)}</ListCard>
      {rest.length > 0 ? (
        <DisclosureButton open={more} onClick={() => setMore((open) => !open)}>
          {more ? "Fewer engines" : "Add more engines"}
        </DisclosureButton>
      ) : null}
      {more && rest.length > 0 ? (
        <ListCard aria-label="More engines">{rest.map(row)}</ListCard>
      ) : null}
    </div>
  );
}
