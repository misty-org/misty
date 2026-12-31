import { useEffect, useState } from "react";
import {
  FieldError,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Text,
  notify,
} from "@misty-ui/desktop";
import { worktreePrefix } from "@misty/work/workspaces/worktreeNames";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { worktreeDefaults, type AgentWorktreePolicy } from "@/features/settings/worktreeDefaults";
import type { SettingsContentProps } from "@/features/settings/settingsTypes";
import { invoke } from "@/native/invoke";

export function WorktreesSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const { startFromRemote, branchPrefix } = worktreeDefaults(document.worktrees);
  const [draft, setDraft] = useState<string>();
  const [agentPolicy, setAgentPolicy] = useState<AgentWorktreePolicy>("ask");
  const prefix = worktreePrefix(draft ?? branchPrefix);
  const exampleBranch = prefix ? `${prefix}/swift-otter` : "swift-otter";

  useEffect(() => {
    let active = true;
    void invoke<AgentWorktreePolicy>("worktree_agent_policy_get")
      .then((value) => {
        if (active && (value === "allow" || value === "ask" || value === "never")) {
          setAgentPolicy(value);
        }
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const updateAgentPolicy = (next: AgentWorktreePolicy) => {
    setAgentPolicy(next);
    void invoke("worktree_agent_policy_set", { policy: next }).catch((error: unknown) => {
      notify({
        tone: "error",
        message: error instanceof Error ? error.message : String(error),
      });
    });
  };

  return (
    <>
      <SettingsRow
        label="Agent worktree creation"
        description="Choose whether agents may create new git worktrees automatically, ask for approval first, or never create them."
      >
        <Select
          value={agentPolicy}
          disabled={working}
          onValueChange={(value) => {
            if (value === "allow" || value === "ask" || value === "never") {
              updateAgentPolicy(value);
            }
          }}
        >
          <SelectTrigger aria-label="Agent worktree creation" className="w-44">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="allow" label="Allow" />
            <SelectItem value="ask" label="Ask first" />
            <SelectItem value="never" label="Never" />
          </SelectContent>
        </Select>
      </SettingsRow>
      <SettingsRow
        label="Start new worktrees from remote"
        description="Suggest the last fetched version of the current branch’s upstream. Without an upstream, try the same branch on origin. If unavailable, use the current commit. Misty won’t fetch automatically."
      >
        <SwitchControl
          checked={startFromRemote}
          disabled={working}
          onChange={(value) => onSettingChange("worktrees", "start_from_remote", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Branch prefix"
        description="Start each new branch name with a prefix such as feat/ or team/fix/. Leave blank for no prefix. Per-repository prefixes override this setting."
      >
        <div className="grid w-50 gap-1">
          <Input
            aria-label="Branch prefix"
            aria-invalid={prefix === null}
            value={draft ?? branchPrefix}
            placeholder="No prefix"
            maxLength={100}
            disabled={working}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return;
              if (event.key === "Enter") {
                event.preventDefault();
                event.currentTarget.blur();
              } else if (event.key === "Escape" && draft !== undefined) {
                event.preventDefault();
                event.stopPropagation();
                setDraft(undefined);
              }
            }}
            onBlur={() => {
              if (prefix === null) return;
              if (prefix !== branchPrefix) onSettingChange("worktrees", "branch_prefix", prefix);
              setDraft(undefined);
            }}
          />
          {prefix === null ? (
            <FieldError message="Use a valid Git prefix of up to 99 characters." />
          ) : (
            <Text size="caption" tone="muted">
              Example: {exampleBranch}
            </Text>
          )}
        </div>
      </SettingsRow>
    </>
  );
}
