import { Folder, Smartphone } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { routes } from "@/shell";
import { useSetupStore, WelcomeNav } from "@/features/account";
import {
  agentAccountId,
  EnginesStep,
  usePersonalAgentsStore,
  type EngineSetupState,
} from "@/features/agents";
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
  StepPage,
  Surface,
  Text,
} from "@misty/ui";

export function SetupPage() {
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

  return <OnboardingView asksSpace={asksSpace} />;
}

function OnboardingView({ asksSpace }: { asksSpace: boolean }) {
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
  const [folders, setFolders] = useState<RecentFolder[]>([]);
  const [selectedFolders, setSelectedFolders] = useState<string[]>([]);

  const [finishing, setFinishing] = useState(false);

  const scanFolders = async () => {
    if (scanningFolders) return;
    setScanningFolders(true);
    try {
      const found = await disk.recentFolders();
      setFolders(found);
      setSelectedFolders(found.map((folder) => folder.path));
      setFoldersScanned(true);
    } catch {
      setFolders([]);
      setSelectedFolders([]);
      setFoldersScanned(true);
    } finally {
      setScanningFolders(false);
    }
  };

  const toggleFolder = (path: string) => {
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

  const needsSpaceName = asksSpace && !joining;
  const canFinish =
    ready.length > 0 && (!asksSpace || (needsSpaceName && Boolean(spaceName.trim())));

  const finish = async () => {
    if (!canFinish || finishing) return;
    setFinishing(true);
    setSpaceError("");
    try {
      if (asksSpace) {
        await createSpace({ name: spaceName.trim() });
      }
      const setup = useSetupStore.getState();
      if (!setup.welcomed) setup.askTabSide();
      setup.finishWelcome();

      const agents = usePersonalAgentsStore.getState();
      await agents.load(agentAccountId()).catch(() => undefined);
      const made = usePersonalAgentsStore.getState().agents;
      const readyAgents = ready
        .map((engine) => made.find((agent) => agent.engine === engine && agent.enabled))
        .filter((agent): agent is NonNullable<typeof agent> => Boolean(agent));
      if (readyAgents[0]) {
        usePersonalAgentsStore.getState().select("global", readyAgents[0].id);
      }
      if (selectedFolders.length && readyAgents.length) {
        await Promise.all(
          readyAgents.flatMap((agent) =>
            selectedFolders.map((path) =>
              disk.giveFolder({ agentId: agent.id, path }).catch(() => undefined),
            ),
          ),
        );
      }
      navigate(from ?? routes.agents, { replace: true });
    } catch (cause) {
      setSpaceError(
        cause instanceof Error ? cause.message : "The Space couldn't be made. Try again.",
      );
      setFinishing(false);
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
        {asksSpace ? (
          <section aria-label="Space" className="grid min-w-0 gap-1.5">
            <div className="flex items-center justify-between gap-2">
              <RowGroupLabel title="Space" />
              <Button
                variant="quiet"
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
                className="min-w-0 flex-1"
              >
                Bring in your folders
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
                No recent folders found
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
              Coming soon
            </Text>
          </Surface>
        </RowGroupSection>
      </RowGroupStack>
    </StepPage>
  );
}
