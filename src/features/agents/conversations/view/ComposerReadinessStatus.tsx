import type { ReactNode } from "react";
import { Download } from "lucide-react";
import { ComposerStatusRow, PaneLoading } from "@misty/ui";
import type { EngineId } from "@/features/engine-config/channels";
import { GetReadyButton, type useAgentReadiness } from "@/features/agents/kit/AgentReadiness";
import { EngineNextStep } from "@/features/agents/engines/EngineNextStep";

export function ComposerReadinessStatus({
  readiness,
  engine,
  engineName,
  status,
}: {
  readiness: ReturnType<typeof useAgentReadiness>;
  engine: string;
  engineName: string;
  status: ReactNode;
}) {
  return readiness.engineHeld && readiness.state !== "sign-in" ? (
    <>
      <ComposerStatusRow
        icon={Download}
        actions={
          readiness.view.loading ? (
            <PaneLoading label={`Checking ${engineName}`} row />
          ) : (
            <EngineNextStep
              engine={engine as EngineId}
              view={readiness.view}
              state={readiness.state}
            />
          )
        }
      >
        {`${engineName} isn't installed`}
      </ComposerStatusRow>
      {status}
    </>
  ) : readiness.kitHeld ? (
    <>
      <ComposerStatusRow icon={Download} actions={<GetReadyButton missing={readiness.missing} />}>
        {readiness.kitLine}
      </ComposerStatusRow>
      {status}
    </>
  ) : (
    status
  );
}
