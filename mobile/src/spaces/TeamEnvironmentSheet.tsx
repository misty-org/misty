import {
  Badge,
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  Field,
  GroupRow,
  Notice,
  PaneLoading,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { Cpu, History, ScrollText, Server, ShieldCheck } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { reasonOf } from "@/model/reason";
import { server } from "@/model/server";
import { useSpace } from "@/model/spaceStore";

type Tab = "policy" | "extensions" | "guide";

interface TeamPlainPolicy {
  environment: string;
  ask_first: string[];
  never_allow: string[];
  notes: string;
}

interface SpaceTeamApprovalPolicy {
  space_id: string;
  revision: number;
  can_edit: boolean;
  plain_policy: TeamPlainPolicy;
  summary: string;
  updated_by_name: string;
  updated_at?: string;
}

interface SpacePermissionHistoryEntry {
  id: string;
  page: string;
  revision: number;
  summary: string;
  updated_by_name: string;
  created_at: string;
}

interface SpaceTeamSkill {
  id: string;
  slug: string;
  name: string;
  description: string;
  version: string;
  enabled: boolean;
}

interface SpaceTeamMcpServer {
  id: string;
  name: string;
  description: string;
  transport: "stdio" | "http" | "sse";
  command: string;
  args: string[];
  url: string;
  env_keys: string[];
  headers_keys: string[];
  enabled: boolean;
}

interface SpaceTeamModelGuide {
  space_id: string;
  revision: number;
  can_edit: boolean;
  content: string;
  updated_by_name: string;
  updated_at?: string;
}

interface SpaceTeamEnvironment {
  space_id: string;
  can_edit: boolean;
  approval_policy: SpaceTeamApprovalPolicy;
  skills: SpaceTeamSkill[];
  mcp_servers: SpaceTeamMcpServer[];
  model_guide: SpaceTeamModelGuide;
}

const PAGE_LABELS: Record<string, string> = {
  plain_policy: "Approval policy",
  social: "Social",
  tasks: "Tasks",
  library: "Library",
  work: "Shared workspaces",
};

const dateFmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

function formatDate(iso?: string): string {
  if (!iso) return "";
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : dateFmt.format(date);
}

/**
 * Mobile sheet for a Space's team environment: read-only view of approval policy & revision
 * history, team skills & MCP server declarations (credentials never sync), and the Space
 * model-selection guide (with admin edit support for the model guide).
 */
export function TeamEnvironmentSheet({
  spaceId,
  open,
  onClose,
}: {
  spaceId: string;
  open: boolean;
  onClose: () => void;
}) {
  const spaceName = useSpace(spaceId)?.space.name ?? "this Space";
  const [tab, setTab] = useState<Tab>("policy");
  const [env, setEnv] = useState<SpaceTeamEnvironment>();
  const [history, setHistory] = useState<SpacePermissionHistoryEntry[]>([]);
  const [loadProblem, setLoadProblem] = useState<string>();
  const [guideDraft, setGuideDraft] = useState("");
  const [savedNotice, setSavedNotice] = useState<string>();
  const { doing, problem, setProblem, run } = useDoing();

  const load = useCallback(async () => {
    setLoadProblem(undefined);
    setProblem(undefined);
    const base = `/spaces/${encodeURIComponent(spaceId)}/team-env`;
    try {
      const [nextEnv, nextHist] = await Promise.all([
        server<SpaceTeamEnvironment>(base),
        server<{ entries: SpacePermissionHistoryEntry[] }>(`${base}/policy/history?limit=30`),
      ]);
      setEnv(nextEnv);
      setHistory(nextHist.entries ?? []);
      setGuideDraft(nextEnv.model_guide.content);
    } catch (reason) {
      setLoadProblem(reasonOf(reason));
    }
  }, [spaceId, setProblem]);

  useEffect(() => {
    if (open) {
      setSavedNotice(undefined);
      void load();
    }
  }, [open, load]);

  const guideDirty = Boolean(env && guideDraft.trim() !== env.model_guide.content.trim());
  const canEditGuide = Boolean(env?.can_edit && env.model_guide.can_edit);

  const saveGuide = () => {
    if (!env || !canEditGuide || !guideDirty) return;
    setSavedNotice(undefined);
    void run("saveGuide", async () => {
      const saved = await server<SpaceTeamModelGuide>(
        `/spaces/${encodeURIComponent(spaceId)}/team-env/model-guide`,
        {
          method: "PUT",
          body: JSON.stringify({
            revision: env.model_guide.revision,
            content: guideDraft.trim(),
          }),
        },
      );
      setEnv((prev) => (prev ? { ...prev, model_guide: saved } : prev));
      setGuideDraft(saved.content);
      setSavedNotice("Model-selection guide saved.");
    });
  };

  const footer =
    tab === "guide" && canEditGuide ? (
      <ButtonPair className="px-3 pt-3">
        <Button
          size="lg"
          variant="quiet"
          label={guideDirty ? "Discard" : "Close"}
          disabled={Boolean(doing)}
          onPress={() => {
            if (guideDirty && env) {
              setGuideDraft(env.model_guide.content);
              setProblem(undefined);
            } else {
              onClose();
            }
          }}
        />
        <Button
          size="lg"
          variant="primary"
          label="Save"
          busy={doing === "saveGuide"}
          disabled={!guideDirty}
          onPress={saveGuide}
        />
      </ButtonPair>
    ) : (
      <View className="px-3 pt-3">
        <Button size="lg" variant="quiet" label="Done" onPress={onClose} />
      </View>
    );

  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title={`Team environment, ${spaceName}`}
      full
      footer={footer}
    >
      <View className="gap-3 pb-4">
        <View className="px-3">
          <ChoiceGroup
            label="Team environment section"
            value={tab}
            options={[
              { value: "policy", label: "Policy" },
              { value: "extensions", label: "Skills & MCP" },
              { value: "guide", label: "Model guide" },
            ]}
            onChange={(next) => {
              setTab(next);
              setSavedNotice(undefined);
            }}
          />
        </View>

        {!env ? (
          <PaneLoading label="Team environment" problem={loadProblem} onRetry={() => void load()} />
        ) : tab === "policy" ? (
          <View className="gap-3">
            <View className="gap-1">
              <SectionHeading title="Space approval policy" />
              <RowGroup note="Stricter rules always win when layered with each member's personal rules and built-in guardrails. Edit policy rules on desktop.">
                <GroupRow
                  icon={ShieldCheck}
                  label="Current revision"
                  value={
                    env.approval_policy.revision > 0
                      ? `Rev #${env.approval_policy.revision}`
                      : "Default"
                  }
                  line={
                    env.approval_policy.updated_at
                      ? `Updated by ${env.approval_policy.updated_by_name || "Space admin"}, ${formatDate(env.approval_policy.updated_at)}`
                      : "Using Misty defaults"
                  }
                />
                <GroupRow
                  label="Ask first"
                  line={
                    env.approval_policy.plain_policy.ask_first.length
                      ? env.approval_policy.plain_policy.ask_first.join("\n")
                      : "None configured"
                  }
                />
                <GroupRow
                  label="Never allow"
                  line={
                    env.approval_policy.plain_policy.never_allow.length
                      ? env.approval_policy.plain_policy.never_allow.join("\n")
                      : "None configured"
                  }
                />
                {env.approval_policy.plain_policy.environment ? (
                  <GroupRow
                    label="Environment"
                    line={env.approval_policy.plain_policy.environment}
                  />
                ) : null}
                {env.approval_policy.plain_policy.notes ? (
                  <GroupRow label="Notes" line={env.approval_policy.plain_policy.notes} />
                ) : null}
              </RowGroup>
            </View>

            <View className="gap-1">
              <SectionHeading title="Permission version history" />
              {history.length === 0 ? (
                <Text size="meta" tone="muted" className="px-4">
                  No saved permission revisions yet.
                </Text>
              ) : (
                <RowGroup>
                  {history.map((item) => (
                    <GroupRow
                      key={item.id}
                      icon={History}
                      label={`${PAGE_LABELS[item.page] ?? item.page}, Rev #${item.revision}`}
                      line={`${item.summary || "Saved revision"} — ${item.updated_by_name || "Space admin"}, ${formatDate(item.created_at)}`}
                    />
                  ))}
                </RowGroup>
              )}
            </View>
          </View>
        ) : tab === "extensions" ? (
          <View className="gap-3">
            <View className="gap-1">
              <SectionHeading title="Team skills" />
              {env.skills.length === 0 ? (
                <Text size="meta" tone="muted" className="px-4">
                  No Team skills published in this Space.
                </Text>
              ) : (
                <RowGroup note="Apply Team skills to your local Hub from Misty on your computer.">
                  {env.skills.map((skill) => (
                    <GroupRow
                      key={skill.id}
                      icon={ScrollText}
                      label={skill.name}
                      line={skill.description || skill.slug}
                      end={
                        <Badge
                          label={skill.enabled ? `v${skill.version}` : "Disabled"}
                          tone={skill.enabled ? "green" : undefined}
                        />
                      }
                    />
                  ))}
                </RowGroup>
              )}
            </View>

            <View className="gap-1">
              <SectionHeading title="Team MCP servers" />
              {env.mcp_servers.length === 0 ? (
                <Text size="meta" tone="muted" className="px-4">
                  No Team MCP servers configured in this Space.
                </Text>
              ) : (
                <RowGroup note="Only non-secret metadata syncs here. API keys and tokens stay strictly local to each member's computer.">
                  {env.mcp_servers.map((mcp) => {
                    const target =
                      mcp.transport === "stdio"
                        ? [mcp.command, ...mcp.args].filter(Boolean).join(" ")
                        : mcp.url;
                    const keyNames = [...mcp.env_keys, ...mcp.headers_keys];
                    const line = [
                      mcp.description || target,
                      keyNames.length > 0 ? `Local keys: ${keyNames.join(", ")}` : undefined,
                    ]
                      .filter(Boolean)
                      .join(" — ");
                    return (
                      <GroupRow
                        key={mcp.id}
                        icon={Server}
                        label={mcp.name}
                        line={line}
                        end={
                          <Badge
                            label={mcp.enabled ? mcp.transport : "Disabled"}
                            tone={mcp.enabled ? "blue" : undefined}
                          />
                        }
                      />
                    );
                  })}
                </RowGroup>
              )}
            </View>
          </View>
        ) : (
          <View className="gap-3 px-3">
            {savedNotice ? <Notice message={savedNotice} /> : null}
            {problem ? <Notice tone="error" message={problem} /> : null}
            <RowGroup note="Layers under repository and folder guides, and above each member's personal global guide.">
              <GroupRow
                icon={Cpu}
                label="Model-selection guide"
                value={env.model_guide.revision > 0 ? `Rev #${env.model_guide.revision}` : "Unset"}
                line={
                  env.model_guide.updated_at
                    ? `Saved by ${env.model_guide.updated_by_name || "Space admin"}, ${formatDate(env.model_guide.updated_at)}`
                    : canEditGuide
                      ? "Write shared guidance for agents in this Space."
                      : "Only Space admins can edit this guide."
                }
              />
            </RowGroup>
            {canEditGuide ? (
              <Field
                label="Shared selection instructions"
                hint="Plain-language guidance for model and effort selection. Never include API keys or secrets."
                value={guideDraft}
                onChangeText={(text) => {
                  setGuideDraft(text);
                  setProblem(undefined);
                  setSavedNotice(undefined);
                }}
                multiline
                numberOfLines={8}
                textAlignVertical="top"
                className="min-h-40"
              />
            ) : (
              <RowGroup>
                <GroupRow
                  label="Current guide"
                  line={
                    env.model_guide.content.trim() || "No Space model-selection guide is set yet."
                  }
                />
              </RowGroup>
            )}
          </View>
        )}
      </View>
    </BottomSheet>
  );
}
