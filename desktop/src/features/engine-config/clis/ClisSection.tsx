import { openExternalLink } from "@/shared/platform/open_external_link";
import { BookOpen, LogOut, MoreHorizontal, RefreshCw } from "lucide-react";
import { Fragment, useState, type ReactNode } from "react";
import { DesktopSettingsRow, DesktopSettingsSection } from "@/features/settings";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  hasMark,
  LogoInitial,
  Mark,
  MenuItem,
  MenuTrigger,
  notify,
  PaneLoading,
  Text,
  Tooltip,
} from "@misty/ui";
import {
  ENGINE_DOCS_URLS,
  ENGINE_NAMES,
  OFFERED_ENGINES,
  type EngineId,
} from "@/features/engine-config/channels/engines";
import { geminiRequirement, geminiSignIn, supportedGemini } from "@/features/engine-config/gemini";
import type { CliVersionStatus } from "./api";
import { SignInButton } from "./SignInButton";
import { SignInDialog } from "./SignInDialog";
import { TERMINAL_AGENT_HELP, type TerminalAgentHelp } from "./terminal_agents";
import { useCliVersionStatus } from "./use_cli_version_status";

function openDocs(url: string) {
  void openExternalLink(url).catch(() =>
    notify({ message: "Couldn't open the link. Try again.", tone: "error" }),
  );
}

export function versionText(raw: string): string {
  const number = raw.match(/\d+(?:\.\d+)+(?:-[0-9A-Za-z.]+)?/);
  return `v${number ? number[0] : raw.trim().replace(/^v/i, "")}`;
}

function StatusLine({
  status,
  error,
  signedIn,
  signInDetail,
}: {
  status: CliVersionStatus | null;
  error: string | null;
  signedIn: boolean | null;
  signInDetail: string | null;
}) {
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

function AgentLogo({ id, name }: { id: string; name: string }) {
  return (
    <Text bare tone="default" className="flex size-8 shrink-0 items-center justify-center">
      {hasMark(`engine:${id}`) ? <Mark of={`engine:${id}`} /> : <LogoInitial name={name} />}
    </Text>
  );
}

function TerminalAgentRow({ agent }: { agent: TerminalAgentHelp }) {
  return (
    <DesktopSettingsRow
      label={agent.name}
      leading={<AgentLogo id={agent.id} name={agent.name} />}
      description={agent.signIn ? `Sign in with ${agent.signIn}` : undefined}
    >
      <Button aria-label={`${agent.name} docs`} onClick={() => openDocs(agent.docs)}>
        Docs
      </Button>
    </DesktopSettingsRow>
  );
}

function CliRow({ engine }: { engine: EngineId }) {
  const { status, signIn, loading, error, refresh } = useCliVersionStatus(engine);
  const name = ENGINE_NAMES[engine];
  const checking = status === null && !error;
  const [signingIn, setSigningIn] = useState<{ provider?: string; signOut?: boolean } | null>(null);
  const update = engine === "gemini" && status?.installed && !supportedGemini(status.localVersion);
  const missing = status !== null && !status.installed;
  const canSignIn =
    engine !== "gemini" &&
    status?.installed === true &&
    signIn !== null &&
    signIn.signedIn !== true;
  let action: ReactNode = null;
  if (missing || update)
    action = (
      <Button
        aria-label={`${update ? "Update" : "Get"} ${name}`}
        onClick={() => openDocs(ENGINE_DOCS_URLS[engine])}
      >
        {update ? "Update" : "Get it"}
      </Button>
    );
  else if (canSignIn) action = <SignInButton onSignIn={setSigningIn} />;
  return (
    <>
      <DesktopSettingsRow
        label={name}
        leading={<AgentLogo id={engine} name={name} />}
        description={
          checking ? undefined : (
            <StatusLine
              status={status}
              error={error}
              signedIn={status?.installed ? (signIn?.signedIn ?? null) : null}
              signInDetail={signIn?.detail ?? null}
            />
          )
        }
      >
        {checking ? (
          <PaneLoading label={`Checking ${name}`} what="the check" row onRetry={refresh} />
        ) : (
          action
        )}
        <DropdownMenu>
          <MenuTrigger label={`${name} actions`} iconOnly icon={MoreHorizontal} />
          <DropdownMenuContent align="end">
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
          </DropdownMenuContent>
        </DropdownMenu>
      </DesktopSettingsRow>
      <SignInDialog
        request={signingIn ? { engine, ...signingIn } : null}
        onClose={() => {
          setSigningIn(null);
          refresh();
        }}
      />
    </>
  );
}

export function ClisSection() {
  return (
    <>
      {OFFERED_ENGINES.map((engine) => (
        <CliRow key={engine} engine={engine} />
      ))}
      <DesktopSettingsSection title="More agents">
        {TERMINAL_AGENT_HELP.map((agent) => (
          <TerminalAgentRow key={agent.id} agent={agent} />
        ))}
      </DesktopSettingsSection>
    </>
  );
}
