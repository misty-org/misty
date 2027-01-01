import { openExternalLink } from "@shared/platform/openExternalLink";
import { BookOpen, Download, Layers, LogOut, RefreshCw } from "lucide-react";
import { Fragment, useEffect, useState, type ReactNode } from "react";
import { DesktopSettingsRow, DesktopSettingsSection } from "@features/settings";
import {
  AgentLogo,
  Button,
  DisclosureButton,
  MenuItem,
  PaneLoading,
  Progress,
  StateMark,
  Text,
  Tooltip,
  notify,
} from "@misty-ui/desktop";
import {
  ENGINE_DOCS_URLS,
  ENGINE_NAMES,
  OFFERED_ENGINES,
  engineSpec,
  type EngineId,
} from "@features/agents/engine-config/channels/engines";
import { OTHER_AGENT_HELP } from "@misty/agent-kit/engines/engineNames";
import { notifyCliConfigChanged } from "@features/agents/engine-config/channels/providers";
import {
  geminiRequirement,
  geminiSignIn,
  supportedGemini,
} from "@features/agents/engine-config/gemini";
import {
  cliManageAPI,
  listenCliManageProgress,
  notifyCliManageChanged,
  type CliManageProgressEvent,
} from "@api/native/cliManage";
import { errorText } from "@shared/lib/format";
import type { CliVersionStatus } from "./api";
import { CliVersionDialog } from "./CliVersionDialog";
import { SignInButton } from "./SignInButton";
import { SignInDialog } from "./SignInDialog";
import { useCliVersionStatus } from "./useCliVersionStatus";

function openDocs(url: string) {
  void openExternalLink(url).catch(() =>
    notify({ message: "Couldn't open the link. Try again.", tone: "error" }),
  );
}

export function versionText(raw: string): string {
  const number = raw.match(/\d+(?:\.\d+)+(?:-[0-9A-Za-z.]+)?/);
  return `v${number ? number[0] : raw.trim().replace(/^v/i, "")}`;
}

function useCliInstaller(engine: string, name: string, onDone: () => void) {
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<CliManageProgressEvent | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);

  useEffect(() => {
    if (!installing) return;
    let stop: (() => void) | null = null;
    let active = true;
    void listenCliManageProgress(engine, (event) => {
      if (!active) return;
      setProgress(event);
    }).then((unlisten) => {
      if (active) stop = unlisten;
      else unlisten();
    });
    return () => {
      active = false;
      stop?.();
    };
  }, [engine, installing]);

  const runInstall = async (version = "latest") => {
    setInstalling(true);
    setInstallError(null);
    try {
      const result = await cliManageAPI.install(engine, version);
      notify({ message: `Installed ${name} v${result.version}` });
      notifyCliManageChanged();
      notifyCliConfigChanged();
      onDone();
    } catch (reason) {
      const message = errorText(reason);
      setInstallError(message);
      notify({ message, tone: "error" });
    } finally {
      setInstalling(false);
      setProgress(null);
    }
  };

  return { installing, progress, installError, runInstall };
}

function StatusLine({
  status,
  error,
  signedIn,
  signInDetail,
  installError,
}: {
  status: CliVersionStatus | null;
  error: string | null;
  signedIn: boolean | null;
  signInDetail: string | null;
  installError?: string | null;
}) {
  if (installError) {
    return (
      <Text bare tone="danger" size="meta">
        {installError}
      </Text>
    );
  }
  if (status === null) {
    return error ? (
      <Tooltip content={error}>
        <span>Couldn’t check</span>
      </Tooltip>
    ) : null;
  }
  if (!status.installed) return <>Not found</>;
  const facts: ReactNode[] = [status.localVersion ? versionText(status.localVersion) : "Installed"];
  if (status.engine === "gemini")
    facts.push(supportedGemini(status.localVersion) ? geminiSignIn : geminiRequirement);
  else if (signedIn !== null)
    facts.push(
      <Tooltip key="sign-in" content={signInDetail ?? ""}>
        <span>{signedIn ? "signed in" : "signed out"}</span>
      </Tooltip>,
    );
  return (
    <>
      {facts.map((fact, index) => (
        <Fragment key={index}>
          {index ? ", " : null}
          {fact}
        </Fragment>
      ))}
    </>
  );
}

function AgentRowLogo({ id, name }: { id: string; name: string }) {
  return (
    <Text bare tone="default" className="flex size-8 shrink-0 items-center justify-center">
      <AgentLogo agent={id} name={name} />
    </Text>
  );
}

function TerminalAgentRow({ agent }: { agent: (typeof OTHER_AGENT_HELP)[number] }) {
  const managed = Boolean(agent.npmPackage);
  const [versionsOpen, setVersionsOpen] = useState(false);
  const { installing, progress, installError, runInstall } = useCliInstaller(
    agent.id,
    agent.name,
    () => undefined,
  );
  const description = installError ? (
    <Text bare tone="danger" size="meta">
      {installError}
    </Text>
  ) : progress ? (
    <span className="grid gap-1">
      <span>{progress.message}</span>
      <Progress value={progress.percent} />
    </span>
  ) : agent.signIn ? (
    `Sign in with ${agent.signIn}`
  ) : undefined;

  return (
    <>
      <DesktopSettingsRow
        label={agent.name}
        leading={<AgentRowLogo id={agent.id} name={agent.name} />}
        description={description}
        menu={
          <>
            {managed ? (
              <MenuItem
                icon={Layers}
                label="Versions"
                disabled={installing}
                onSelect={() => setVersionsOpen(true)}
              />
            ) : null}
            <MenuItem icon={BookOpen} label="Docs" onSelect={() => openDocs(agent.docs)} />
          </>
        }
      >
        {managed ? (
          <Button
            aria-label={`Install ${agent.name}`}
            disabled={installing}
            onClick={() => void runInstall("latest")}
          >
            Install
          </Button>
        ) : (
          <Button aria-label={`${agent.name} docs`} onClick={() => openDocs(agent.docs)}>
            Docs
          </Button>
        )}
      </DesktopSettingsRow>
      {versionsOpen ? (
        <CliVersionDialog engine={agent.id} onClose={() => setVersionsOpen(false)} />
      ) : null}
    </>
  );
}

function CliRow({ engine }: { engine: EngineId }) {
  const { status, signIn, loading, error, refresh } = useCliVersionStatus(engine);
  const name = ENGINE_NAMES[engine];
  const managed = Boolean(engineSpec(engine)?.npmPackage);
  const checking = status === null && !error;
  const [signingIn, setSigningIn] = useState<{ provider?: string; signOut?: boolean } | null>(null);
  const [versionsOpen, setVersionsOpen] = useState(false);
  const { installing, progress, installError, runInstall } = useCliInstaller(engine, name, refresh);
  const update = engine === "gemini" && status?.installed && !supportedGemini(status.localVersion);
  const missing = status !== null && !status.installed;
  const canSignIn =
    engine !== "gemini" &&
    status?.installed === true &&
    signIn !== null &&
    signIn.signedIn !== true;

  let action: ReactNode = null;
  if (missing || update) {
    if (managed) {
      action = (
        <Button
          aria-label={`${update ? "Update" : "Install"} ${name}`}
          variant="primary"
          disabled={installing}
          onClick={() => void runInstall("latest")}
        >
          {update ? "Update" : "Install"}
        </Button>
      );
    } else {
      action = (
        <Button
          aria-label={`${update ? "Update" : "Get"} ${name}`}
          onClick={() => openDocs(ENGINE_DOCS_URLS[engine])}
        >
          {update ? "Update" : "Get it"}
        </Button>
      );
    }
  } else if (canSignIn) {
    action = <SignInButton onSignIn={setSigningIn} />;
  }

  const ready =
    status?.installed === true &&
    !update &&
    (engine === "gemini" || signIn === null || signIn.signedIn === true);
  const waiting = status?.installed === true && (update || canSignIn);

  return (
    <>
      <DesktopSettingsRow
        label={name}
        leading={<AgentRowLogo id={engine} name={name} />}
        description={
          checking ? undefined : progress ? (
            <span className="grid gap-1">
              <span>{progress.message}</span>
              <Progress value={progress.percent} />
            </span>
          ) : (
            <StatusLine
              status={status}
              error={error}
              signedIn={status?.installed ? (signIn?.signedIn ?? null) : null}
              signInDetail={signIn?.detail ?? null}
              installError={installError}
            />
          )
        }
        menu={
          <>
            {managed ? (
              <>
                <MenuItem
                  icon={Download}
                  label={status?.installed ? "Update" : "Install"}
                  disabled={installing}
                  onSelect={() => void runInstall("latest")}
                />
                <MenuItem
                  icon={Layers}
                  label="Versions"
                  disabled={installing}
                  onSelect={() => setVersionsOpen(true)}
                />
              </>
            ) : null}
            {engine !== "gemini" && status?.installed && signIn?.signedIn ? (
              <MenuItem
                icon={LogOut}
                label="Sign out"
                onSelect={() => setSigningIn({ signOut: true })}
              />
            ) : null}
            <MenuItem
              icon={BookOpen}
              label="Docs"
              onSelect={() => openDocs(ENGINE_DOCS_URLS[engine])}
            />
            <MenuItem icon={RefreshCw} label="Check again" disabled={loading} onSelect={refresh} />
          </>
        }
      >
        {checking ? (
          <PaneLoading label={`Checking ${name}`} what="the check" row onRetry={refresh} />
        ) : (
          <>
            {ready ? <StateMark kind="done" label={`${name} ready`} /> : null}
            {waiting ? (
              <StateMark
                kind="waiting"
                label={update ? `${name} update required` : `${name} needs sign-in`}
              />
            ) : null}
            {action}
          </>
        )}
      </DesktopSettingsRow>
      <SignInDialog
        request={signingIn ? { engine, ...signingIn } : null}
        onClose={() => {
          setSigningIn(null);
          refresh();
        }}
      />
      {versionsOpen ? (
        <CliVersionDialog
          engine={engine}
          onChanged={refresh}
          onClose={() => setVersionsOpen(false)}
        />
      ) : null}
    </>
  );
}

export function ClisSection() {
  const [showMore, setShowMore] = useState(false);
  return (
    <>
      <DesktopSettingsSection title="Installed" section="engines-clis">
        {OFFERED_ENGINES.map((engine) => (
          <CliRow key={engine} engine={engine} />
        ))}
      </DesktopSettingsSection>
      <DisclosureButton open={showMore} onClick={() => setShowMore((open) => !open)}>
        {showMore
          ? "Hide more terminal agents"
          : `Show ${OTHER_AGENT_HELP.length} more terminal agents`}
      </DisclosureButton>
      {showMore ? (
        <DesktopSettingsSection title="More terminal agents" section="engines-more">
          {OTHER_AGENT_HELP.map((agent) => (
            <TerminalAgentRow key={agent.id} agent={agent} />
          ))}
        </DesktopSettingsSection>
      ) : null}
    </>
  );
}
