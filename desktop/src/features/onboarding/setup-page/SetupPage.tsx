import { Smartphone } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { apiSessionInvalidEvent, readAPISessionGeneration } from "@/api/client/session";
import { routes } from "@/shell";
import { useSetupStore, WelcomeNav } from "@/features/account";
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
import { inviteToken, useSpacesStore } from "@/features/spaces";
import {
  Button,
  FieldError,
  Input,
  PaneLoading,
  RowGroupLabel,
  RowGroupSection,
  RowGroupStack,
  StepPage,
  Surface,
  Text,
} from "@misty/ui";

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

function OnboardingView({ asksSpace, reset }: { asksSpace: boolean; reset(): void }) {
  const navigate = useNavigate();
  const location = useLocation();
  const from = (location.state as { from?: string } | null)?.from;
  const createSpace = useSpacesStore((state) => state.createSpace);

  const [spaceName, setSpaceName] = useState("");
  const [spaceError, setSpaceError] = useState("");
  const [joining, setJoining] = useState(false);
  const [inviteLink, setInviteLink] = useState("");
  const [inviteError, setInviteError] = useState("");

  const [ready, setReady] = useState<EngineId[]>([]);
  const onEngineState = useCallback((engine: EngineId, state: EngineSetupState) => {
    setReady((current) => {
      const has = current.includes(engine);
      if (state === "ready" && !has) return [...current, engine];
      if (state !== "ready" && has) return current.filter((id) => id !== engine);
      return current;
    });
  }, []);

  const [created, setCreated] = useState("");
  const [owner] = useState(setupOwner);
  const live = useRef(false);
  const lock = useRef(false);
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
  const [finishing, setFinishing] = useState(false);

  const joinWithInvite = () => {
    const token = inviteToken(inviteLink);
    if (!token) {
      setInviteError("That isn't an invite link.");
      return;
    }
    navigate(`/invite/${encodeURIComponent(token)}`);
  };

  const needsSpaceName = asksSpace && !created && !joining;
  const canFinish =
    ready.length > 0 && (!asksSpace || !!created || (needsSpaceName && Boolean(spaceName.trim())));

  const complete = () => {
    if (!current()) return;
    const setup = useSetupStore.getState();
    if (!setup.welcomed) setup.askTabSide();
    setup.finishWelcome();
    navigate(from ?? routes.agents, { replace: true });
  };

  const finish = async () => {
    if (!canFinish || lock.current || !current()) return;
    lock.current = true;
    setFinishing(true);
    setSpaceError("");
    try {
      if (asksSpace && !created) {
        const result = await createSpace({ name: spaceName.trim() });
        if (!current()) return;
        setCreated(result.space.id);
      }
      complete();
    } catch (cause) {
      setSpaceError(
        cause instanceof Error ? cause.message : "The Space couldn't be made. Try again.",
      );
    } finally {
      lock.current = false;
      if (live.current) setFinishing(false);
    }
  };

  return (
    <StepPage
      nav={<WelcomeNav />}
      label="Setup steps"
      steps={1}
      current={0}
      title="Welcome to Misty"
      actions={
        <Button variant="primary" disabled={!canFinish || finishing} onClick={() => void finish()}>
          Done
        </Button>
      }
    >
      <RowGroupStack>
        {asksSpace && !created ? (
          <section aria-label="Space" className="grid min-w-0 gap-1.5">
            <div className="flex items-center justify-between gap-2">
              <RowGroupLabel title="Space" />
              <Button
                variant="quiet"
                disabled={finishing}
                onClick={() => {
                  setJoining((open) => !open);
                  setSpaceError("");
                  setInviteError("");
                }}
              >
                {joining ? "New Space" : "Join with invite"}
              </Button>
            </div>
            {joining ? (
              <div className="grid gap-1.5">
                <div className="flex items-center gap-2">
                  <div className="min-w-0 flex-1">
                    <Input
                      autoFocus
                      aria-label="Invite link"
                      value={inviteLink}
                      placeholder="misty://open/invite/…"
                      onChange={(event) => {
                        setInviteLink(event.target.value);
                        setInviteError("");
                      }}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") joinWithInvite();
                      }}
                    />
                  </div>
                  <Button disabled={!inviteLink.trim()} onClick={joinWithInvite}>
                    Join
                  </Button>
                </div>
                {inviteError ? <FieldError message={inviteError} /> : null}
              </div>
            ) : (
              <div className="grid gap-1.5">
                <Input
                  autoFocus
                  aria-label="Space name"
                  disabled={finishing}
                  maxLength={64}
                  value={spaceName}
                  placeholder="Space name"
                  onChange={(event) => {
                    setSpaceName(event.target.value);
                    setSpaceError("");
                  }}
                />
                {spaceError ? <FieldError message={spaceError} /> : null}
              </div>
            )}
          </section>
        ) : null}

        <section aria-label="Engines" className="grid min-w-0 gap-1.5">
          <RowGroupLabel title="Engines" />
          <EnginesStep onState={onEngineState} />
        </section>

        <RowGroupSection title="Phone">
          <Surface tone="none" radius="lg" className="flex min-h-12 items-center gap-3 px-4 py-2">
            <Text bare tone="muted" className="flex shrink-0">
              <Smartphone aria-hidden="true" />
            </Text>
            <Text bare size="control" weight="medium" tone="bright" full className="min-w-0 flex-1">
              Use Misty on your phone
            </Text>
            <Text
              bare
              size="control"
              tone="muted"
              className="inline-flex h-8 shrink-0 items-center px-2"
            >
              Pair from Mobile
            </Text>
          </Surface>
        </RowGroupSection>
      </RowGroupStack>
    </StepPage>
  );
}
