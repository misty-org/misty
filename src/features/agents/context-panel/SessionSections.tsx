// Sections after OpenChamber's session sidebar (MIT, Copyright (c) 2025 Bohdan Triapitsyn).
import {
  Brain,
  ChartNoAxesColumn,
  CircleDot,
  Coins,
  Clock,
  GitMerge,
  GitPullRequest,
  GitPullRequestClosed,
  GitPullRequestDraft,
  Hourglass,
  Library,
  MessagesSquare,
  Play,
  Plug,
  Receipt,
  ScrollText,
  TimerReset,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useCachedResource } from "@/api/cache/cached_resource";
import { useWorkspaceViewId } from "@/features/app-windows";
import { readonlyReasonText, useMcpInventory } from "@/features/engine-config/mcp";
import { useInstalledSkills } from "@/features/engine-config/skills";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { Switch, Tooltip } from "@misty/ui";
import { formatTokens, tookText } from "@/features/agents/conversations/view/meta/format";
import { openAgentsHub } from "@/features/agents/hub/agents_hub_store";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { mistyEngine } from "@/features/agents/engines/engines_api";
import { formatCost, turnStats } from "./chat_usage";
import { gitAPI, type BranchPullRequest } from "./git/git_api";
import { useLaunchScripts } from "./launch-script/launch_scripts";
import { runLaunchScript } from "./launch-script/run_launch_script";
import { Row, Section } from "./SessionRows";
import { terminalChatKey } from "./terminal/terminal_store";

const noScripts: never[] = [];

export function StartCommandRows(props: { conversationId: string; folder: string }) {
  const entries = useLaunchScripts((state) => state.byFolder[props.folder] ?? noScripts);
  const chat = terminalChatKey(props.conversationId, useWorkspaceViewId());
  useEffect(() => {
    if (props.folder)
      void useLaunchScripts
        .getState()
        .load(props.folder)
        .catch(() => undefined);
  }, [props.folder]);
  return entries.map((entry) => (
    <Row
      key={entry.id}
      icon={Play}
      label={entry.label || entry.script}
      onOpen={() => void runLaunchScript(chat, props.folder, entry).catch(() => undefined)}
    />
  ));
}

function pullRequestStatus(pr: BranchPullRequest): string {
  if (pr.state === "MERGED") return "Merged";
  if (pr.state === "CLOSED") return "Closed";
  if (pr.checks === "failing") return "Checks failing";
  if (pr.checks === "pending") return "Checks running";
  if (pr.checks === "passing") return "Checks passing";
  return pr.draft ? "Draft" : "Open";
}

function pullRequestIcon(pr: BranchPullRequest): LucideIcon {
  if (pr.state === "MERGED") return GitMerge;
  if (pr.state === "CLOSED") return GitPullRequestClosed;
  return pr.draft ? GitPullRequestDraft : GitPullRequest;
}

function useEngineSkills(engine: string): number | null {
  const skills = useInstalledSkills(engine !== mistyEngine);
  return useMemo(() => {
    if (!skills.targets.some((target) => target.id === engine)) return null;
    return skills.skills.filter((skill) => skill.targets.includes(engine as never)).length;
  }, [skills.skills, skills.targets, engine]);
}

export function ContextSources(props: { engine: string; folder: string; branch?: string }) {
  const [open, setOpen] = useState(true);
  const prKey =
    props.folder && props.branch ? `agents/branch-pr:${props.folder}:${props.branch}` : null;
  const pr = useCachedResource(prKey, () => gitAPI.pullRequest(props.folder)).data ?? null;
  const skills = useEngineSkills(props.engine);
  if (!pr && skills === null) return null;
  const subject = [
    pr?.issues.length ? (pr.issues.length === 1 ? "1 issue" : `${pr.issues.length} issues`) : null,
    pr ? "1 PR" : null,
  ]
    .filter(Boolean)
    .join(" and ");
  return (
    <Section
      title="Context sources"
      icon={Library}
      subject={subject || undefined}
      open={open}
      onToggle={() => setOpen((value) => !value)}
    >
      {pr?.issues.map((issue) => (
        <Row
          key={issue.number}
          icon={CircleDot}
          label={issue.title ? `#${issue.number} ${issue.title}` : `Issue #${issue.number}`}
          value={issue.state ? (issue.state === "OPEN" ? "Open" : "Closed") : undefined}
          onOpen={issue.url ? () => void openExternalLink(issue.url!) : undefined}
        />
      ))}
      {pr ? (
        <Row
          icon={pullRequestIcon(pr)}
          label={`#${pr.number} ${pr.title}`}
          value={pullRequestStatus(pr)}
          onOpen={() => void openExternalLink(pr.url)}
        />
      ) : null}
      {skills === null ? null : (
        <Row
          icon={ScrollText}
          label="Skills"
          value={String(skills)}
          onOpen={() => openAgentsHub("skills")}
        />
      )}
    </Section>
  );
}

export function McpServers(props: { engine: string; folder: string }) {
  const [open, setOpen] = useState(true);
  const outside = props.engine !== mistyEngine;
  const store = useMcpInventory(outside ? props.folder || null : null);
  const engine = outside
    ? store.inventory?.engines.find((item) => item.id === props.engine)
    : undefined;
  const entries = engine?.support === "none" ? [] : (engine?.config.entries ?? []);
  if (!entries.length) return null;
  const on = entries.filter((entry) => entry.enabled).length;
  const names = new Map<string, number>();
  for (const entry of entries) names.set(entry.name, (names.get(entry.name) ?? 0) + 1);
  return (
    <Section
      title="MCP"
      icon={Plug}
      subject={`${on}/${entries.length}`}
      open={open}
      onToggle={() => setOpen((value) => !value)}
    >
      {entries.map((entry) => {
        const reason = entry.writable ? "" : readonlyReasonText(entry);
        const toggle = (
          <Switch
            aria-label={`${entry.name} on`}
            checked={entry.enabled}
            disabled={!entry.writable || store.pendingId === entry.id}
            onCheckedChange={(enabled) =>
              void store.setEnabled(entry, enabled).catch(() => undefined)
            }
          />
        );
        return (
          <Row
            key={entry.id}
            label={(names.get(entry.name) ?? 0) > 1 ? `${entry.name} (${entry.scope})` : entry.name}
            value={
              reason ? (
                <Tooltip content={reason}>
                  <span className="flex">{toggle}</span>
                </Tooltip>
              ) : (
                toggle
              )
            }
          />
        );
      })}
      <Row icon={Plug} label="All MCP servers" onOpen={() => openAgentsHub("mcp")} />
    </Section>
  );
}

export function TurnStats(props: { conversationId: string }) {
  const [open, setOpen] = useState(false);
  const messages = useMistyStore(
    (state) => state.conversations.find((chat) => chat.id === props.conversationId)?.messages,
  );
  const stats = useMemo(() => turnStats(messages ?? []), [messages]);
  if (!stats.finished && !stats.stopped) return null;
  const turns = stats.finished + stats.stopped;
  return (
    <Section
      title="Turn stats"
      icon={ChartNoAxesColumn}
      subject={turns === 1 ? "1 turn" : `${turns} turns`}
      open={open}
      onToggle={() => setOpen((value) => !value)}
    >
      <Row
        icon={MessagesSquare}
        label="Replies"
        value={
          stats.stopped
            ? `${stats.finished} finished, ${stats.stopped} stopped`
            : String(stats.finished)
        }
      />
      {stats.lastMs ? <Row icon={Clock} label="Last turn" value={tookText(stats.lastMs)} /> : null}
      {stats.averageMs ? (
        <Row icon={Hourglass} label="Average turn" value={tookText(stats.averageMs)} />
      ) : null}
      {stats.longestMs && turns > 1 ? (
        <Row icon={TimerReset} label="Longest turn" value={tookText(stats.longestMs)} />
      ) : null}
      {stats.lastIn !== undefined ? (
        <Row
          icon={Coins}
          label="Last turn tokens"
          value={`${formatTokens(stats.lastIn)} in, ${formatTokens(stats.lastOut ?? 0)} out`}
        />
      ) : null}
      {stats.lastReasoning ? (
        <Row icon={Brain} label="Reasoning" value={formatTokens(stats.lastReasoning)} />
      ) : null}
      {stats.averageCostUsd !== undefined ? (
        <Row icon={Receipt} label="Cost per turn" value={formatCost(stats.averageCostUsd)} />
      ) : null}
    </Section>
  );
}
