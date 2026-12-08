import { useCallback, useEffect, useState } from "react";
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
import { inviteToken, useSpacesStore } from "@/features/spaces";
import { appIcons, Button, Field, Input, PaneLoading, spaceIcons, StepPage } from "@misty/ui";

const EngineIcon = appIcons.engines;
const SpaceIcon = spaceIcons.space;

function SpaceStep({ onDone }: { onDone(): void }) {
  const navigate = useNavigate();
  const createSpace = useSpacesStore((state) => state.createSpace);
  const [name, setName] = useState("");
  const [nameError, setNameError] = useState("");
  const [link, setLink] = useState("");
  const [linkError, setLinkError] = useState("");
  const [busy, setBusy] = useState(false);
  const create = async () => {
    const trimmed = name.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    setNameError("");
    try {
      await createSpace({ name: trimmed });
      onDone();
    } catch (cause) {
      setNameError(
        cause instanceof Error ? cause.message : "The Space couldn't be made. Try again.",
      );
    } finally {
      setBusy(false);
    }
  };
  const join = () => {
    const token = inviteToken(link);
    if (!token) return setLinkError("That isn't an invite link.");
    navigate(`/invite/${encodeURIComponent(token)}`);
  };
  return (
    <StepPage
      nav={<WelcomeNav />}
      label="Setup steps"
      steps={2}
      current={0}
      icon={<SpaceIcon aria-hidden="true" />}
      title="Make your Space"
      actions={
        <Button variant="primary" disabled={!name.trim() || busy} onClick={() => void create()}>
          Create Space
        </Button>
      }
    >
      <div className="grid gap-6">
        <Field label="Space name" error={nameError || undefined}>
          <Input
            autoFocus
            maxLength={64}
            value={name}
            onChange={(event) => {
              setName(event.target.value);
              setNameError("");
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") void create();
            }}
          />
        </Field>
        <div className="grid gap-2">
          <Field label="Or join with an invite" error={linkError || undefined}>
            <Input
              value={link}
              placeholder="misty://open/invite/…"
              onChange={(event) => {
                setLink(event.target.value);
                setLinkError("");
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") join();
              }}
            />
          </Field>
          <div>
            <Button disabled={!link.trim()} onClick={join}>
              Join
            </Button>
          </div>
        </div>
      </div>
    </StepPage>
  );
}

export function SetupPage() {
  const spacesReady = useSpacesStore((state) => state.snapshotReady);
  const hasSpace = useSpacesStore((state) => state.spaces.length > 0);
  const spacesError = useSpacesStore((state) => state.error);
  const loadSpaces = useSpacesStore((state) => state.load);
  const [asksSpace, setAsksSpace] = useState<boolean>();
  const [spaceDone, setSpaceDone] = useState(false);
  useEffect(() => {
    if (!spacesReady) void Promise.resolve(loadSpaces()).catch(() => undefined);
  }, [spacesReady, loadSpaces]);
  if (asksSpace === undefined && spacesReady) setAsksSpace(!hasSpace);
  if (asksSpace === undefined)
    return (
      <PaneLoading
        label="Loading Spaces"
        what="your Spaces"
        error={spacesReady ? null : spacesError}
        onRetry={() => void Promise.resolve(loadSpaces({ force: true })).catch(() => undefined)}
      />
    );
  if (asksSpace && !spaceDone) return <SpaceStep onDone={() => setSpaceDone(true)} />;
  return <EnginesSetup steps={asksSpace ? 2 : 1} />;
}

function EnginesSetup({ steps }: { steps: number }) {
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
      steps={steps}
      current={steps - 1}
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
