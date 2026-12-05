import { useCallback, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { routes } from "@/app/shell";
import { useSetupStore, WelcomeNav } from "@/features/account";
import {
  agentAccountId,
  canBeDefault,
  EnginesStep,
  setDefaultEngine,
  useEnginesList,
  usePersonalAgentsStore,
  type EngineSetupState,
} from "@/features/agents";
import type { EngineId } from "@/features/engine-config/channels";
import { appIcons, Button, StepPage } from "@misty/ui";

const EngineIcon = appIcons.engines;

export function SetupPage() {
  const navigate = useNavigate();
  const location = useLocation();
  const from = (location.state as { from?: string } | null)?.from;
  const [finishing, setFinishing] = useState(false);
  const [ready, setReady] = useState<EngineId[]>([]);
  const onState = useCallback((engine: EngineId, state: EngineSetupState) => {
    setReady((current) => {
      const has = current.includes(engine);
      if (state === "ready" && !has) return [...current, engine];
      if (state !== "ready" && has) return current.filter((id) => id !== engine);
      return current;
    });
  }, []);
  const engines = useEnginesList();
  const unfit = useCallback(
    (engine: EngineId) => {
      const info = engines.data?.find((item) => item.id === engine);
      return Boolean(info) && !canBeDefault({ ...info!, installed: true });
    },
    [engines.data],
  );
  const capable = ready.filter((engine) => !unfit(engine));
  const [picked, setPicked] = useState<EngineId>();
  const chosen = picked && capable.includes(picked) ? picked : capable[0];

  const finish = async () => {
    if (finishing) return;
    setFinishing(true);
    const setup = useSetupStore.getState();
    if (!setup.welcomed) setup.askTabSide();
    setup.finishWelcome();
    const agents = usePersonalAgentsStore.getState();
    await agents.load(agentAccountId()).catch(() => undefined);
    const made = usePersonalAgentsStore.getState().agents;
    if (chosen) await setDefaultEngine(chosen).catch(() => undefined);
    const starter = [chosen, ...ready]
      .map((engine) => made.find((agent) => agent.engine === engine && agent.enabled))
      .find(Boolean);
    if (starter) usePersonalAgentsStore.getState().select("global", starter.id);
    navigate(from ?? routes.agents, { replace: true });
  };

  return (
    <StepPage
      nav={<WelcomeNav />}
      label="Setup steps"
      steps={1}
      current={0}
      icon={<EngineIcon aria-hidden="true" />}
      title="Pick your default engine"
      actions={
        <Button variant="primary" disabled={!chosen || finishing} onClick={() => void finish()}>
          Start using Misty
        </Button>
      }
    >
      <EnginesStep onState={onState} chosen={chosen} onChoose={setPicked} unfit={unfit} />
    </StepPage>
  );
}
