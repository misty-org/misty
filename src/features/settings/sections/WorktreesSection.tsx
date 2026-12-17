// Adapted from T3 Code WorktreesSettings and BranchNamingSettings at
// 3230a8a3. MIT © 2026 T3 Tools Inc.
import { useState } from "react";
import { FieldError, Input } from "@misty/ui";
import { worktreePrefix } from "@/shared/lib/worktree_branch";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { worktreeDefaults } from "@/features/settings/worktree_defaults";
import type { SettingsContentProps } from "@/features/settings/settings_types";

export function WorktreesSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const { startFromRemote, branchPrefix } = worktreeDefaults(document.worktrees);
  const [draft, setDraft] = useState<string>();
  const prefix = worktreePrefix(draft ?? branchPrefix);
  return (
    <>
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
        description="Start each new branch name with a prefix such as feat/ or team/fix/. Leave blank to enter the whole name yourself."
      >
        <div className="grid w-50 max-w-full gap-1">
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
          {prefix === null && (
            <FieldError message="Use a valid Git prefix of up to 99 characters." />
          )}
        </div>
      </SettingsRow>
    </>
  );
}
