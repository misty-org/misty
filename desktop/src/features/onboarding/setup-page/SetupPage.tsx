import { Bell, FolderGit2, Layers, Smartphone } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { apiSessionInvalidEvent, readAPISessionGeneration } from "@/api/client/session";
import { routes } from "@/shell";
import { useAuth, useSetupStore } from "@/features/account";
import {
  agentAccountId,
  EnginesStep,
  useAgentAccountId,
  type EngineSetupState,
} from "@/features/agents";
import {
  currentProfile,
  currentWindowId,
  spaceWindow,
  useProfileWindowStore,
  useSpaceWindowStore,
} from "@/features/app-windows";
import type { EngineId } from "@/features/engine-config/channels";
import { useSpacesStore } from "@/features/spaces";
import { useMessageNotices } from "@/shared/lib/messageNotices";
import {
  Button,
  InlineLink,
  PaneLoading,
  RowGroup,
  SettingsRow,
  StepPage,
  Switch,
} from "@misty-ui/desktop";
import { SpaceStep } from "./SpaceStep";

const setupOwner = () =>
  JSON.stringify([
    agentAccountId(),
    readAPISessionGeneration(),
    currentProfile().id,
    currentWindowId(),
    spaceWindow().key,
  ]);

export function SetupPage() {
  const account = useAgentAccountId();
  const scope = useSpaceWindowStore((s) => s.identity.key);
  const profile = useProfileWindowStore((s) => s.profile.id);
  const windowId = useProfileWindowStore((s) => s.windowId);
  const [epoch, setEpoch] = useState(0);
  const reset = useCallback(() => setEpoch((n) => n + 1), []);
  useEffect(() => {
    window.addEventListener(apiSessionInvalidEvent, reset);
    return () => window.removeEventListener(apiSessionInvalidEvent, reset);
  }, [reset]);
  return (
    <AccountSetup
      key={JSON.stringify([account, scope, profile, windowId, readAPISessionGeneration(), epoch])}
      reset={reset}
    />
  );
}

function AccountSetup({ reset }: { reset(): void }) {
  const spacesReady = useSpacesStore((state) => state.snapshotReady);
  const hasSpace = useSpacesStore((state) => state.spaces.length > 0);
  const spacesError = useSpacesStore((state) => state.error);
  const loadSpaces = useSpacesStore((state) => state.load);
  const [asksSpace, setAsksSpace] = useState<boolean>();

  useEffect(() => {
    if (!spacesReady) void Promise.resolve(loadSpaces()).catch(() => undefined);
  }, [spacesReady, loadSpaces]);

  if (asksSpace === undefined && spacesReady) setAsksSpace(!hasSpace);

  if (asksSpace === undefined) {
    return (
      <PaneLoading
        label="Loading Spaces"
        what="your Spaces"
        error={spacesReady ? null : spacesError}
        onRetry={() => void Promise.resolve(loadSpaces({ force: true })).catch(() => undefined)}
      />
    );
  }

  return <OnboardingView asksSpace={asksSpace} reset={reset} />;
}

type Step = "space" | "agents" | "basics" | "phone";

function OnboardingView({ asksSpace, reset }: { asksSpace: boolean; reset(): void }) {
  const navigate = useNavigate();
  const location = useLocation();
  const { accounts, logout } = useAuth();
  const from = (location.state as { from?: string } | null)?.from;
  // Someone who lost their last Space has the rest set up already.
  const [spaceOnly] = useState(() => asksSpace && useSetupStore.getState().welcomed);
  const [steps] = useState<Step[]>(
    spaceOnly
      ? ["space"]
      : asksSpace
        ? ["space", "agents", "basics", "phone"]
        : ["agents", "basics", "phone"],
  );
  const [step, setStep] = useState<Step>(steps[0]!);

  const noticesEnabled = useMessageNotices((state) => state.value.spaces !== "off");
  const soundEnabled = useMessageNotices((state) => state.value.sound);
  const setNotices = useCallback((enabled: boolean) => {
    useMessageNotices.getState().set((current) => ({
      ...current,
      spaces: enabled ? "mentions" : "off",
    }));
  }, []);
  const setSound = useCallback((sound: boolean) => {
    useMessageNotices.getState().set((current) => ({
      ...current,
      sound,
    }));
  }, []);

  const [ready, setReady] = useState<EngineId[]>([]);
  const onEngineState = useCallback((engine: EngineId, state: EngineSetupState) => {
    setReady((current) => {
      const has = current.includes(engine);
      if (state === "ready" && !has) return [...current, engine];
      if (state !== "ready" && has) return current.filter((id) => id !== engine);
      return current;
    });
  }, []);

  const [owner] = useState(setupOwner);
  const live = useRef(false);
  useLayoutEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const current = () => {
    if (!live.current) return false;
    if (owner === setupOwner()) return true;
    reset();
    return false;
  };

  const complete = () => {
    if (!ready.length || !current()) return;
    useSetupStore.getState().finishWelcome();
    navigate(from ?? routes.build, { replace: true });
  };

  const page = { label: "Setup steps", steps: steps.length, current: steps.indexOf(step) };
  const signOutFoot = (
    <>
      {accounts.length > 1 ? (
        <>
          <InlineLink onClick={() => navigate(routes.signIn, { state: { addingAccount: true } })}>
            Switch account
          </InlineLink>
          {" or "}
        </>
      ) : null}
      <InlineLink onClick={() => void logout()}>Sign out</InlineLink>
    </>
  );

  if (step === "space")
    return (
      <SpaceStep
        page={page}
        current={current}
        onDone={() =>
          spaceOnly ? navigate(from ?? routes.build, { replace: true }) : setStep("agents")
        }
      />
    );
  if (step === "agents")
    return (
      <StepPage
        {...page}
        key="agents"
        wide
        title="Set up your agents"
        line="They run on this computer with your own accounts. Get at least one ready to go on."
        foot={signOutFoot}
        actions={
          <Button
            variant="primary"
            size="lg"
            disabled={ready.length === 0}
            onClick={() => current() && setStep("basics")}
          >
            Continue
          </Button>
        }
      >
        <EnginesStep onState={onEngineState} />
      </StepPage>
    );
  if (step === "basics")
    return (
      <StepPage
        {...page}
        key="basics"
        wide
        onBack={() => setStep("agents")}
        icon={<Bell />}
        title="Notifications and basics"
        line="Choose how Misty reaches you while agents work, and see how your workspace fits together."
        actions={
          <Button
            variant="primary"
            size="lg"
            onClick={() => current() && setStep("phone")}
          >
            Continue
          </Button>
        }
      >
        <div className="grid gap-4 text-left">
          <RowGroup>
            <SettingsRow
              label="Desktop notifications"
              description="Alert you when an agent asks a question, needs approval, or finishes a run."
            >
              <Switch
                aria-label="Desktop notifications"
                checked={noticesEnabled}
                onCheckedChange={setNotices}
              />
            </SettingsRow>
            <SettingsRow
              label="Notification sound"
              description="Play a subtle tone when a Space mention or approval arrives."
            >
              <Switch
                aria-label="Notification sound"
                checked={soundEnabled}
                disabled={!noticesEnabled}
                onCheckedChange={setSound}
              />
            </SettingsRow>
          </RowGroup>

          <RowGroup>
            <SettingsRow
              label="Folders and isolated worktrees"
              description="Open any local folder in Build, or spin up parallel branches under .worktrees without touching your main checkout."
            >
              <FolderGit2 aria-hidden="true" />
            </SettingsRow>
            <SettingsRow
              label="Import existing tools anytime"
              description="Use the sidebar import cards or Settings → General to bring in projects, tasks, workflows, calendars, notes, bookmarks, and channels."
            >
              <Layers aria-hidden="true" />
            </SettingsRow>
          </RowGroup>
        </div>
      </StepPage>
    );
  return (
    <StepPage
      {...page}
      key="phone"
      onBack={() => setStep("basics")}
      icon={<Smartphone />}
      title="Use Misty on your phone"
      line="Your agents keep working on this computer, and your phone shows you what they do. Sign in there with the same account, then confirm the phone here."
      actions={
        <Button variant="primary" size="lg" onClick={complete}>
          Done
        </Button>
      }
    />
  );
}
