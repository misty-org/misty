// T3 Code SourceControlSettings and SourceControlWritingSettings at 3230a8a3
// (MIT © 2026 T3 Tools Inc.). The writer is the local private thread a person
// chooses when preparing each draft. No provider action runs on page load.
import { useEffect, useRef, useState } from "react";
import {
  Button,
  SourceControlTools,
  Text,
  Textarea,
  type SourceControlToolStatus,
} from "@misty/ui";
import { SourceWriters } from "./SourceWriters";
import { invoke } from "@/native/invoke";
import { DesktopSettingsRow as SettingsRow, type SettingsContentProps } from "@/features/settings";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { sourceControlValues } from "@/features/settings/source_control";
import {
  maxInstructions,
  readInstructions,
  saveInstructions,
  useInstructionScope,
  type InstructionKind,
} from "./source_instructions";

function LocalTools() {
  const [status, setStatus] = useState<SourceControlToolStatus>();
  const [pending, setPending] = useState(false);
  const [failed, setFailed] = useState(false);
  const busy = useRef(false);
  const check = async () => {
    if (busy.current) return;
    busy.current = true;
    setStatus(undefined);
    setPending(true);
    setFailed(false);
    try {
      const result = await invoke<SourceControlToolStatus>("repo_source_control_status");
      for (const name of ["git", "github", "gitlab"] as const) {
        const values = name === "git" ? ["available"] : ["verified"];
        if (![...values, "missing", "unverified", "timed-out"].includes(result[name]))
          throw Error();
      }
      setStatus({ git: result.git, github: result.github, gitlab: result.gitlab });
    } catch {
      setFailed(true);
    } finally {
      busy.current = false;
      setPending(false);
    }
  };
  return (
    <SettingsRow
      label="Local Git tools"
      description="Check Git and verify the local CLI sessions for github.com and gitlab.com. This contacts installed providers without displaying account details."
      stacked
    >
      <SourceControlTools
        status={status}
        pending={pending}
        failed={failed}
        onCheck={() => void check()}
      />
    </SettingsRow>
  );
}

function Instructions({ scope, kind }: { scope: string; kind: InstructionKind }) {
  const [saved, setSaved] = useState<string>();
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const label = kind === "writing" ? "Writing instructions" : "Guide instructions";
  useEffect(() => {
    let live = true;
    setError("");
    void readInstructions(scope, kind).then(
      (value) => {
        if (live) {
          setSaved(value);
          setText(value);
        }
      },
      () => {
        if (live) setError("Couldn’t read your instructions.");
      },
    );
    return () => {
      live = false;
    };
  }, [scope, kind, attempt]);
  const save = async () => {
    if (saved === undefined || pending) return;
    const next = text.trim();
    setPending(true);
    setError("");
    try {
      await saveInstructions(scope, kind, saved, next);
      setSaved(next);
      setText(next);
    } catch {
      setError(
        "Couldn’t save. Copy your draft before reopening this page to check for other changes.",
      );
    } finally {
      setPending(false);
    }
  };
  return (
    <SettingsRow
      label={label}
      indent
      stacked
      description="Saved separately for your account and profile on this device. Applies across Spaces. Leave out secrets."
    >
      <div className="grid min-w-0 flex-1 gap-2">
        <Textarea
          aria-label={label}
          rows={3}
          disabled={pending || saved === undefined}
          maxLength={maxInstructions}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        {error && (
          <Text role="alert" size="meta" tone="danger" wrap>
            {error}
          </Text>
        )}
        <div>
          {saved === undefined && error ? (
            <Button onClick={() => setAttempt(attempt + 1)}>Retry</Button>
          ) : (
            <Button
              variant="secondary"
              disabled={pending || saved === undefined || saved === text.trim()}
              onClick={() => void save()}
            >
              Save instructions
            </Button>
          )}
        </div>
      </div>
    </SettingsRow>
  );
}

export function SourceControlSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const scope = useInstructionScope();
  const settings = sourceControlValues(document.git);
  const select = (key: string, value: string, choices: [string, string][]) => (
    <DropdownControl
      value={value}
      disabled={working}
      onValueChange={(next) => onSettingChange("git", key, next)}
      options={choices.map(([id, label]) => ({ value: id, label }))}
    />
  );
  const toggle = (key: string, checked: boolean) => (
    <SwitchControl
      checked={checked}
      disabled={working}
      onChange={(next) => onSettingChange("git", key, next)}
    />
  );
  const instructions = (kind: InstructionKind) =>
    scope ? (
      <Instructions key={scope + kind} scope={scope} kind={kind} />
    ) : (
      <Text size="control" tone="muted" wrap>
        Choose a profile to save instructions.
      </Text>
    );
  return (
    <>
      <LocalTools key={scope} />
      {scope && <SourceWriters owner={scope} />}
      <SettingsRow
        label="Writing style"
        description="Choose how your writer drafts commit messages and pull request titles and descriptions."
      >
        {select("writing_style", settings.style, [
          ["repo_conventions", "Repository conventions"],
          ["conventional_commits", "Conventional Commits"],
          ["custom", "Custom"],
        ])}
      </SettingsRow>
      {settings.style === "custom" && instructions("writing")}
      <SettingsRow
        label="Follow pull request templates"
        description="Ask the writer to use the repository’s pull request template when available."
      >
        {toggle("templates", settings.templates)}
      </SettingsRow>
      <SettingsRow
        label="Review guides"
        description="Show Guide beside Files on pull requests. Prepare a walkthrough in a private agent thread."
      >
        {toggle("review_guides", settings.guides)}
      </SettingsRow>
      {settings.guides && instructions("guide")}
      <SettingsRow
        label="Create draft pull requests"
        description="Start with Create as draft selected. You can change it before creating each pull request."
      >
        {toggle("draft", settings.draft)}
      </SettingsRow>
      <SettingsRow
        label="Pull request filter"
        description="Choose the initial list when opening a repository on this device."
      >
        {select("filter", settings.filter, [
          ["open", "Open"],
          ["merged", "Merged"],
          ["closed", "Closed"],
          ["all", "All"],
        ])}
      </SettingsRow>
      <SettingsRow label="Pull request order" description="Sort new review lists on this device.">
        {select("sort", settings.sort, [
          ["newest", "Newest first"],
          ["oldest", "Oldest first"],
          ["updated", "Recently updated"],
        ])}
      </SettingsRow>
      <SettingsRow
        label="Preferred merge method"
        description="Preselect a method when GitHub allows it. You still confirm each merge."
      >
        {select("merge", settings.merge, [
          ["repository", "GitHub default"],
          ["squash", "Squash and merge"],
          ["merge", "Merge commit"],
          ["rebase", "Rebase and merge"],
        ])}
      </SettingsRow>
      <SettingsRow
        label="Refresh visible reviews"
        description="Check open pull requests while their overview is visible and idle. Closed requests refresh less often. You can always refresh manually."
      >
        {select("refresh", settings.refresh, [
          ["off", "Manual only"],
          ["default", "Every minute"],
          ["reduced", "Every 5 minutes"],
          ["minimal", "Every 10 minutes"],
        ])}
      </SettingsRow>
    </>
  );
}
