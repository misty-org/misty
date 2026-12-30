import type { ConfigurableEngineId } from "@/features/engine-config/channels/engines";
import { EngineProgramSection } from "./EngineProgramSection";

export function EngineSetupSections({ engine }: { engine: ConfigurableEngineId }) {
  return <EngineProgramSection key={engine} engine={engine} />;
}
