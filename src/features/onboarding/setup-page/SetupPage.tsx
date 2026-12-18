import { Folder, Smartphone } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { apiSessionInvalidEvent, readAPISessionGeneration } from "@/api/client/session";
import { routes } from "@/shell";
import { useSetupStore, WelcomeNav } from "@/features/account";
import {
  agentAccountId,
  EnginesStep,
  useAgentAccountId,
  usePersonalAgentsStore,
  type EngineSetupState,
} from "@/features/agents";
import { useProfileWindowStore, useSpaceWindowStore } from "@/features/app-windows";
import {
  giveSelectedFolders,
  setupAgents,
  setupOwner,
  type SetupRecipient,
  type FolderApproval,
} from "./folder_access";
import { SetupSessionImport } from "./SetupSessionImport";
import type { EngineId } from "@/features/engine-config/channels";
import { disk, type RecentFolder } from "@/features/files";
import { inviteToken, useSpacesStore } from "@/features/spaces";
import {
  Button,
  Checkbox,
  FieldError,
  Input,
  PaneLoading,
  RowGroupLabel,
  RowGroupSection,
  RowGroupStack,
  SetupFolderAccess,
  StepPage,
  Surface,
  Text,
} from "@misty/ui";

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

  const [scanningFolders, setScanningFolders] = useState(false);
  const [foldersScanned, setFoldersScanned] = useState(false);
  const [scanError, setScanError] = useState(false);
  const [folders, setFolders] = useState<RecentFolder[]>([]);
  const [selectedFolders, setSelectedFolders] = useState<string[]>([]);
  const [recipients, setRecipients] = useState<SetupRecipient[]>();
  const [failed, setFailed] = useState<FolderApproval[]>([]);
  const [created, setCreated] = useState("");
  const [owner] = useState(setupOwner);
  const live = useRef(false);
  const lock = useRef(false);
  const engines = useRef(ready);
  useLayoutEffect(() => {
    engines.current = ready;
  }, [ready]);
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

  const scanFolders = async () => {
    if (scanningFolders || lock.current || !current()) return;
    setScanningFolders(true);
    setScanError(false);
    setSelectedFolders([]);
    try {
      const found = await disk.recentFolders();
      if (!current()) return;
      setFolders(found);
      setFoldersScanned(true);
    } catch {
      if (!current()) return;
      setFolders([]);
      setScanError(true);
      setFoldersScanned(true);
    } finally {
      setScanningFolders(false);
    }
  };

  const toggleFolder = (path: string) => {
    if (lock.current || recipients || !current()) return;
    setSelectedFolders((current) =>
      current.includes(path) ? current.filter((item) => item !== path) : [...current, path],
    );
  };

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

  const complete = (destination?: string) => {
    if (!current()) return;
    const setup = useSetupStore.getState();
    if (!setup.welcomed) setup.askTabSide();
    setup.finishWelcome();
    navigate(destination ?? from ?? routes.agents, { replace: true });
  };

  const finish = async (skip = false) => {
    if (!canFinish || lock.current || !current()) return;
    lock.current = true;
    setFinishing(true);
    setSpaceError("");
    try {
      let space = created;
      if (asksSpace && !created) {
        const result = await createSpace({ name: spaceName.trim() });
        if (!current()) return;
        space = result.space.id;
        setCreated(space);
      }
      const agents = usePersonalAgentsStore.getState();
      const loaded = await agents.load(agentAccountId()).then(
        () => true,
        () => false,
      );
      if (!current()) return;
      const readyAgents = loaded ? setupAgents(engines.current, space) : [];
      if (readyAgents[0]) {
        usePersonalAgentsStore.getState().select("global", readyAgents[0].id);
      }
      if (!skip && selectedFolders.length) setRecipients(readyAgents);
      else complete();
    } catch (cause) {
      setSpaceError(
        cause instanceof Error ? cause.message : "The Space couldn't be made. Try again.",
      );
    } finally {
      lock.current = false;
      if (live.current) setFinishing(false);
    }
  };

  const grant = async (requests: FolderApproval[]) => {
    if (!requests.length || lock.current || !current()) return;
    lock.current = true;
    setFinishing(true);
    try {
      const remaining = await giveSelectedFolders(requests, current, () =>
        setupAgents(engines.current, created),
      );
      if (!current()) return;
      if (remaining.length) setFailed(remaining);
      else complete();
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
        <>
          {!!selectedFolders.length && (
            <Button
              variant="quiet"
              disabled={!canFinish || finishing}
              onClick={() => void finish(true)}
            >
              Skip folders
            </Button>
          )}
          <Button
            variant="primary"
            disabled={!canFinish || finishing}
            onClick={() => void finish()}
          >
            {selectedFolders.length
              ? needsSpaceName
                ? "Create Space and review"
                : "Review folder access"
              : "Done"}
          </Button>
        </>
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

        <RowGroupSection title="Folders">
          {!foldersScanned ? (
            <Surface tone="none" radius="lg" className="flex min-h-12 items-center gap-3 px-4 py-2">
              <Text bare tone="muted" className="flex shrink-0">
                <Folder aria-hidden="true" />
              </Text>
              <Text
                bare
                size="control"
                weight="medium"
                tone="bright"
                full
                wrap
                className="min-w-0 flex-1"
              >
                Find recent folders. You choose which agents get access.
              </Text>
              <Button disabled={scanningFolders} onClick={() => void scanFolders()}>
                Find folders
              </Button>
            </Surface>
          ) : folders.length === 0 ? (
            <Surface tone="none" radius="lg" className="flex min-h-12 items-center gap-3 px-4 py-2">
              <Text bare tone="muted" className="flex shrink-0">
                <Folder aria-hidden="true" />
              </Text>
              <Text bare size="control" tone="muted" full className="min-w-0 flex-1">
                {scanError ? "Couldn’t find recent folders." : "No recent folders found"}
              </Text>
              <Button disabled={scanningFolders} onClick={() => void scanFolders()}>
                Try again
              </Button>
            </Surface>
          ) : (
            <>
              <Surface
                tone="none"
                radius="lg"
                className="flex min-h-12 items-center gap-3 px-4 py-2"
              >
                <Text
                  bare
                  size="control"
                  weight="medium"
                  tone="bright"
                  full
                  className="min-w-0 flex-1"
                >
                  {selectedFolders.length} selected
                </Text>
                <Button
                  variant="quiet"
                  disabled={finishing}
                  onClick={() => {
                    setFoldersScanned(false);
                    setFolders([]);
                    setSelectedFolders([]);
                  }}
                >
                  Clear
                </Button>
              </Surface>
              {folders.map((folder) => {
                const checked = selectedFolders.includes(folder.path);
                return (
                  <Surface
                    key={folder.path}
                    tone="none"
                    radius="lg"
                    wash="card"
                    className="flex min-h-12 cursor-pointer items-center gap-3 px-4 py-2"
                    onClick={() => toggleFolder(folder.path)}
                  >
                    <Checkbox
                      checked={checked}
                      aria-label={folder.name}
                      onCheckedChange={() => toggleFolder(folder.path)}
                      onClick={(event) => event.stopPropagation()}
                    />
                    <Text
                      bare
                      size="control"
                      weight="medium"
                      tone="bright"
                      full
                      className="min-w-0 flex-1"
                    >
                      {folder.name}
                    </Text>
                    <Text bare size="meta" tone="muted" className="max-w-44 shrink-0">
                      {folder.path}
                    </Text>
                  </Surface>
                );
              })}
            </>
          )}
        </RowGroupSection>
        {recipients && (
          <SetupFolderAccess
            folders={selectedFolders}
            agents={recipients}
            busy={finishing}
            failed={failed.map(({ agent, path }) => ({ name: agent.name, path }))}
            onBack={() => {
              if (!lock.current) {
                setRecipients(undefined);
                setFailed([]);
              }
            }}
            onSkip={() => {
              if (!lock.current) complete();
            }}
            onRetry={() => void (failed.length ? grant(failed) : finish())}
            onGrant={(ids, writes) =>
              void grant(
                recipients
                  .filter((agent) => ids.includes(agent.id))
                  .flatMap((agent) => selectedFolders.map((path) => ({ agent, path, writes }))),
              )
            }
          />
        )}

        <SetupSessionImport
          ready={ready.length > 0}
          disabled={finishing || !!recipients}
          onOpenThread={(route) => complete(route)}
        />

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
