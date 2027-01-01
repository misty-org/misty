import { useEffect, useState } from "react";
import { Check, GitPullRequest, History, Shield, X } from "lucide-react";
import {
  Badge,
  Button,
  ChoiceGroup,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IndicatorDot,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverText,
  PopoverTrigger,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";
import { saveCustomSkill, splitSkillMarkdown } from "./skillManagement";
import {
  buildSimpleLineDiff,
  loadAllPendingSkillChanges,
  loadSkillGovernanceModeFromHost,
  readPendingSkillChanges,
  readSkillGovernanceMode,
  recordSkillVersion,
  removePendingSkillChange,
  setFollowedSkillRepo,
  writeSkillGovernanceMode,
  type PendingSkillChange,
  type SkillGovernanceMode,
} from "./skillStore";

const governanceLabels: Record<SkillGovernanceMode, string> = {
  frozen: "Frozen",
  supervised: "Supervised",
  self_evolving: "Self-evolving",
};

const governanceDescriptions: Record<SkillGovernanceMode, string> = {
  frozen: "Agents cannot propose or apply edits to skills.",
  supervised: "Agent edits to skills wait for your approval before applying.",
  self_evolving: "Approved agents may update skills automatically with version history.",
};

/** Compact toolbar trigger + popover for skill edit governance and pending changes. */
export function SkillGovernanceTrigger({
  onOpenQueue,
  pendingCount,
}: {
  onOpenQueue(): void;
  pendingCount: number;
}) {
  const [open, setOpen] = useState(false);
  const [mode, setMode] = useState<SkillGovernanceMode>(() => readSkillGovernanceMode());

  useEffect(() => {
    let active = true;
    void loadSkillGovernanceModeFromHost().then((hostMode) => {
      if (active) setMode(hostMode);
    });
    return () => {
      active = false;
    };
  }, []);

  const updateMode = (next: SkillGovernanceMode) => {
    setMode(next);
    writeSkillGovernanceMode(next);
    notify({
      message:
        next === "frozen"
          ? "Skills frozen: agent edits are blocked by the host."
          : next === "supervised"
            ? "Supervised mode: agent skill changes wait for your approval."
            : "Self-evolving mode: approved agents may update skills with version history.",
    });
  };

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <span className="relative flex">
          <Button variant="quiet" icon={Shield}>
            {governanceLabels[mode]}
          </Button>
          {pendingCount > 0 ? <IndicatorDot state="waiting" className="top-0.5 right-0.5" /> : null}
        </span>
      </PopoverTrigger>
      <PopoverContent align="end" size="md">
        <PopoverHeader
          title="Agent skill edits"
          detail={pendingCount > 0 ? `${pendingCount} pending` : undefined}
        />
        <PopoverBody>
          <div className="grid gap-3">
            <ChoiceGroup<SkillGovernanceMode>
              label="Skill edit governance"
              value={mode}
              onChange={updateMode}
              options={[
                { value: "frozen", label: "Frozen" },
                { value: "supervised", label: "Supervised" },
                { value: "self_evolving", label: "Self-evolving" },
              ]}
            />
            <PopoverText>{governanceDescriptions[mode]}</PopoverText>
          </div>
        </PopoverBody>
        <PopoverActions>
          <Button
            variant={pendingCount > 0 ? "primary" : "secondary"}
            onClick={() => {
              setOpen(false);
              onOpenQueue();
            }}
          >
            {pendingCount > 0 ? `Review changes (${pendingCount})` : "Pending changes (0)"}
          </Button>
        </PopoverActions>
      </PopoverContent>
    </Popover>
  );
}

export function SkillGovernanceBar({
  onOpenQueue,
  pendingCount,
}: {
  onOpenQueue(): void;
  pendingCount: number;
}) {
  const [mode, setMode] = useState<SkillGovernanceMode>(() => readSkillGovernanceMode());

  useEffect(() => {
    let active = true;
    void loadSkillGovernanceModeFromHost().then((hostMode) => {
      if (active) setMode(hostMode);
    });
    return () => {
      active = false;
    };
  }, []);

  const updateMode = (next: SkillGovernanceMode) => {
    setMode(next);
    writeSkillGovernanceMode(next);
    notify({
      message:
        next === "frozen"
          ? "Skills frozen: agent edits are blocked by the host."
          : next === "supervised"
            ? "Supervised mode: agent skill changes wait for your approval."
            : "Self-evolving mode: approved agents may update skills with version history.",
    });
  };

  return (
    <div className="flex items-center justify-between gap-2 border-b border-[var(--workbench-divider)] px-(--ui-page-inset) py-1.5">
      <div className="flex min-w-0 items-center gap-2">
        <Text bare tone="muted">
          <Shield aria-hidden="true" />
        </Text>
        <Text size="caption" tone="muted">
          Agent edits:
        </Text>
        <ChoiceGroup<SkillGovernanceMode>
          label="Skill edit governance"
          size="sm"
          value={mode}
          onChange={updateMode}
          options={[
            { value: "frozen", label: "Frozen" },
            { value: "supervised", label: "Supervised" },
            { value: "self_evolving", label: "Self-evolving" },
          ]}
        />
      </div>
      <Button variant={pendingCount > 0 ? "primary" : "quiet"} size="sm" onClick={onOpenQueue}>
        Pending changes ({pendingCount})
      </Button>
    </div>
  );
}

export function SkillChangeReviewDialog({
  open,
  onClose,
  onChanged,
  onApproveRepoUpdate,
}: {
  open: boolean;
  onClose(): void;
  onChanged(): void;
  onApproveRepoUpdate?: (repoUrl: string) => Promise<void>;
}) {
  const [items, setItems] = useState<PendingSkillChange[]>(() => readPendingSkillChanges());
  const [busyId, setBusyId] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let active = true;
    const sync = () => {
      void loadAllPendingSkillChanges().then((all) => {
        if (active) setItems(all);
      });
    };
    sync();
    window.addEventListener("misty:skill-pending-changed", sync);
    return () => {
      active = false;
      window.removeEventListener("misty:skill-pending-changed", sync);
    };
  }, [open]);

  const approve = async (item: PendingSkillChange) => {
    setBusyId(item.id);
    try {
      if (item.source === "repo" && item.repoUrl && onApproveRepoUpdate) {
        recordSkillVersion(item.skillId, item.beforeContent, "Before followed repo update");
        await onApproveRepoUpdate(item.repoUrl);
        if (item.targetCommit) {
          setFollowedSkillRepo(item.repoUrl, true, item.targetCommit);
        }
        recordSkillVersion(
          item.skillId,
          item.afterContent,
          `Approved repo update: ${item.summary}`,
        );
        removePendingSkillChange(item.id);
        setItems(await loadAllPendingSkillChanges());
        onChanged();
        notify({ message: `Approved and updated repository ${item.skillName}.` });
        return;
      }
      recordSkillVersion(item.skillId, item.beforeContent, "Before agent/repo update");
      const parsed = splitSkillMarkdown(item.afterContent, item.skillName, item.summary);
      const isGeneratedId =
        item.skillId.startsWith("repo-update:") || item.skillId.startsWith("managed-skill:");
      await saveCustomSkill({
        skillId: isGeneratedId ? undefined : item.skillId,
        name: parsed.name || item.skillName,
        description: parsed.description || item.summary,
        instructions: parsed.instructions || item.afterContent,
        overwrite: true,
        fromAgent: item.source === "agent",
      });
      if (item.hostProposalId && hasTauriInternals()) {
        await invoke("agent_proposal_resolve", {
          id: item.hostProposalId,
          kind: "proposal",
          status: "approved",
        });
      }
      recordSkillVersion(item.skillId, item.afterContent, `Approved: ${item.summary}`);
      removePendingSkillChange(item.id);
      setItems(await loadAllPendingSkillChanges());
      onChanged();
      notify({ message: `Approved and applied changes to ${item.skillName}.` });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setBusyId(null);
    }
  };

  const reject = async (item: PendingSkillChange) => {
    setBusyId(item.id);
    try {
      if (item.hostProposalId && hasTauriInternals()) {
        await invoke("agent_proposal_resolve", {
          id: item.hostProposalId,
          kind: "proposal",
          status: "declined",
        });
      }
      removePendingSkillChange(item.id);
      setItems(await loadAllPendingSkillChanges());
      onChanged();
      notify({ message: `Rejected proposed change to ${item.skillName}.` });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setBusyId(null);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Skill changes awaiting approval</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {items.length === 0 ? (
            <EmptyState
              icon={History}
              title="No pending skill changes"
              line="Edits proposed by agents or updates from followed skill repositories appear here before applying."
            />
          ) : (
            <div className="flex flex-col gap-3">
              {items.map((item) => (
                <Surface
                  key={item.id}
                  tone="faint"
                  edge="hairline"
                  radius="lg"
                  className="flex flex-col gap-2 p-3"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <Text size="meta" weight="medium">
                        {item.skillName}
                      </Text>
                      <Badge tone={item.source === "repo" ? "blue" : "amber"}>
                        {item.source === "repo" ? "Followed repo" : `Agent: ${item.authorLabel}`}
                      </Badge>
                    </div>
                    <Text size="caption" tone="muted">
                      {new Date(item.createdAt).toLocaleString()}
                    </Text>
                  </div>
                  <Text size="caption" tone="muted" wrap>
                    {item.summary}
                  </Text>
                  <div className="max-h-52 overflow-auto rounded-[var(--radius-sm)]">
                    <CodeBlock code={buildSimpleLineDiff(item.beforeContent, item.afterContent)} />
                  </div>
                  <div className="flex justify-end gap-2">
                    {item.repoUrl ? (
                      <Button
                        variant="quiet"
                        size="sm"
                        icon={GitPullRequest}
                        onClick={() => {
                          void navigator.clipboard?.writeText(
                            buildSimpleLineDiff(item.beforeContent, item.afterContent),
                          );
                          notify({
                            message: "Copied diff patch for opening a PR on the skill repo.",
                          });
                        }}
                      >
                        Copy patch for PR
                      </Button>
                    ) : null}
                    <Button
                      variant="secondary"
                      size="sm"
                      icon={X}
                      disabled={busyId !== null}
                      onClick={() => void reject(item)}
                    >
                      Reject
                    </Button>
                    <Button
                      variant="primary"
                      size="sm"
                      icon={Check}
                      disabled={busyId !== null}
                      onClick={() => void approve(item)}
                    >
                      Approve
                    </Button>
                  </div>
                </Surface>
              ))}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
