import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Pencil, Plus, ShieldAlert, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  Field,
  IconButton,
  Input,
  OptionSelect,
  PaneLoading,
  Surface,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import type { Space, SpaceConversation } from "@/features/spaces/api/dto/entities";
import type {
  AutoModTriggerKind,
  SpaceAutoModRule,
  SpaceAutoModRuleInput,
} from "@misty/work/spaces/moderationApi";
import { spacesAPI } from "@/features/spaces/api/api";

const triggerLabels: Record<AutoModTriggerKind, string> = {
  blocked_words: "Blocked words",
  mention_limit: "Too many mentions",
  spam_burst: "Rapid spam messages",
};

const timeoutOptions = [
  { value: "0", label: "No timeout" },
  { value: "300", label: "5 minutes" },
  { value: "600", label: "10 minutes" },
  { value: "3600", label: "1 hour" },
  { value: "86400", label: "1 day" },
] as const;

export function SpaceAutoModPage({
  space,
  channels,
  bar,
}: {
  space: Space;
  channels: SpaceConversation[];
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const [rules, setRules] = useState<SpaceAutoModRule[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [editing, setEditing] = useState<SpaceAutoModRule | "new" | null>(null);

  const textChannels = channels.filter((c) => c.kind === "text");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      setRules(await spacesAPI.autoModRules(space.id));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load automatic rules.");
    } finally {
      setLoading(false);
    }
  }, [space.id]);

  useEffect(() => {
    void load();
  }, [load]);

  const toggleRule = async (rule: SpaceAutoModRule, enabled: boolean) => {
    const previous = rule.enabled;
    setRules((current) => current.map((r) => (r.id === rule.id ? { ...r, enabled } : r)));
    try {
      const updated = await spacesAPI.updateAutoModRule(space.id, rule.id, {
        name: rule.name,
        enabled,
        trigger_kind: rule.trigger_kind,
        keywords: rule.keywords,
        mention_limit: rule.mention_limit,
        spam_count: rule.spam_count,
        spam_window_seconds: rule.spam_window_seconds,
        check_profiles: rule.check_profiles,
        action_block: rule.action_block,
        action_alert_conversation_id: rule.action_alert_conversation_id,
        action_timeout_seconds: rule.action_timeout_seconds,
      });
      setRules((current) => current.map((r) => (r.id === updated.id ? updated : r)));
      notify({
        message: enabled ? `Enabled "${rule.name}".` : `Disabled "${rule.name}".`,
        action: {
          label: "Undo",
          onSelect: () => void toggleRule(updated, previous),
        },
      });
    } catch (err) {
      setRules((current) =>
        current.map((r) => (r.id === rule.id ? { ...r, enabled: previous } : r)),
      );
      notify({
        message: err instanceof Error ? err.message : "Could not update rule.",
        tone: "error",
      });
    }
  };

  const removeRule = async (rule: SpaceAutoModRule) => {
    setRules((current) => current.filter((r) => r.id !== rule.id));
    try {
      await spacesAPI.deleteAutoModRule(space.id, rule.id);
      notify({
        message: `Deleted "${rule.name}".`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .createAutoModRule(space.id, {
                name: rule.name,
                enabled: rule.enabled,
                trigger_kind: rule.trigger_kind,
                keywords: rule.keywords,
                mention_limit: rule.mention_limit,
                spam_count: rule.spam_count,
                spam_window_seconds: rule.spam_window_seconds,
                check_profiles: rule.check_profiles,
                action_block: rule.action_block,
                action_alert_conversation_id: rule.action_alert_conversation_id,
                action_timeout_seconds: rule.action_timeout_seconds,
              })
              .then(() => void load())
              .catch(() => undefined);
          },
        },
      });
    } catch (err) {
      void load();
      notify({
        message: err instanceof Error ? err.message : "Could not delete rule.",
        tone: "error",
      });
    }
  };

  const summaryFor = (rule: SpaceAutoModRule) => {
    const parts: string[] = [];
    if (rule.trigger_kind === "blocked_words") {
      parts.push(
        `${rule.keywords.length} blocked ${rule.keywords.length === 1 ? "word" : "words"}`,
      );
      if (rule.check_profiles) parts.push("checks nicknames");
    } else if (rule.trigger_kind === "mention_limit") {
      parts.push(`More than ${rule.mention_limit} mentions`);
    } else {
      parts.push(`${rule.spam_count} messages in ${rule.spam_window_seconds}s`);
    }
    const actions: string[] = [];
    if (rule.action_block) actions.push("Block");
    if (rule.action_alert_conversation_id) {
      const ch = textChannels.find((c) => c.id === rule.action_alert_conversation_id);
      actions.push(ch ? `Alert #${ch.title}` : "Alert channel");
    }
    if (rule.action_timeout_seconds > 0) {
      const opt = timeoutOptions.find((o) => Number(o.value) === rule.action_timeout_seconds);
      actions.push(`Time out (${opt ? opt.label : `${rule.action_timeout_seconds}s`})`);
    }
    return `${parts.join(", ")} -> ${actions.join(", ")}`;
  };

  return (
    <div className="flex flex-col gap-4">
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            Automatic rules
          </Text>
        ),
        actions: (
          <Button variant="primary" icon={Plus} onClick={() => setEditing("new")}>
            New rule
          </Button>
        ),
      })}

      {loading ? (
        <PaneLoading label="Loading automatic rules" inline />
      ) : error ? (
        <ErrorState
          inline
          title="Could not load automatic rules"
          line={error}
          action={{ label: "Try again", variant: "secondary", onClick: () => void load() }}
        />
      ) : rules.length === 0 ? (
        <EmptyState
          inline
          icon={ShieldAlert}
          title="No automatic rules yet"
          action={{ label: "Create a rule", icon: Plus, onClick: () => setEditing("new") }}
        />
      ) : (
        <div className="flex flex-col gap-2">
          {rules.map((rule) => (
            <Surface
              key={rule.id}
              tone="card"
              radius="md"
              className="flex items-center justify-between gap-3 px-3.5 py-2.5"
            >
              <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                <div className="flex items-center gap-2">
                  <Text size="control" weight="semibold" tone="bright">
                    {rule.name}
                  </Text>
                  <Badge>{triggerLabels[rule.trigger_kind]}</Badge>
                </div>
                <Text size="caption" tone="muted" wrap>
                  {summaryFor(rule)}
                </Text>
              </div>
              <div className="flex items-center gap-2">
                <Switch
                  aria-label={`Toggle ${rule.name}`}
                  checked={rule.enabled}
                  onCheckedChange={(checked) => void toggleRule(rule, checked)}
                />
                <IconButton label={`Edit ${rule.name}`} onClick={() => setEditing(rule)}>
                  <Pencil />
                </IconButton>
                <IconButton label={`Delete ${rule.name}`} onClick={() => void removeRule(rule)}>
                  <Trash2 />
                </IconButton>
              </div>
            </Surface>
          ))}
        </div>
      )}

      {editing ? (
        <AutoModRuleDialog
          spaceId={space.id}
          rule={editing === "new" ? null : editing}
          channels={textChannels}
          onClose={() => setEditing(null)}
          onSaved={(saved) => {
            setRules((current) =>
              current.some((item) => item.id === saved.id)
                ? current.map((item) => (item.id === saved.id ? saved : item))
                : [...current, saved],
            );
            setEditing(null);
          }}
        />
      ) : null}
    </div>
  );
}

function AutoModRuleDialog({
  spaceId,
  rule,
  channels,
  onClose,
  onSaved,
}: {
  spaceId: string;
  rule: SpaceAutoModRule | null;
  channels: SpaceConversation[];
  onClose: () => void;
  onSaved: (rule: SpaceAutoModRule) => void;
}) {
  const [name, setName] = useState(rule?.name ?? "");
  const [triggerKind, setTriggerKind] = useState<AutoModTriggerKind>(
    rule?.trigger_kind ?? "blocked_words",
  );
  const [keywordsText, setKeywordsText] = useState((rule?.keywords ?? []).join(", "));
  const [mentionLimit, setMentionLimit] = useState(String(rule?.mention_limit ?? 5));
  const [spamCount, setSpamCount] = useState(String(rule?.spam_count ?? 5));
  const [spamWindow, setSpamWindow] = useState(String(rule?.spam_window_seconds ?? 10));
  const [checkProfiles, setCheckProfiles] = useState(rule?.check_profiles ?? false);
  const [actionBlock, setActionBlock] = useState(rule?.action_block ?? true);
  const [alertChannel, setAlertChannel] = useState(rule?.action_alert_conversation_id ?? "");
  const [timeoutSecs, setTimeoutSecs] = useState(String(rule?.action_timeout_seconds ?? 0));
  const [saving, setSaving] = useState(false);

  const submit = async () => {
    if (saving) return;
    const keywords = keywordsText
      .split(/[\n,]/)
      .map((item) => item.trim())
      .filter(Boolean);
    if (!name.trim()) {
      notify({ message: "Give this rule a name.", tone: "error" });
      return;
    }
    if (triggerKind === "blocked_words" && keywords.length === 0) {
      notify({ message: "Add at least one word or phrase.", tone: "error" });
      return;
    }
    if (!actionBlock && !alertChannel && Number(timeoutSecs) === 0) {
      notify({ message: "Pick at least one action when this rule matches.", tone: "error" });
      return;
    }
    const payload: SpaceAutoModRuleInput = {
      name: name.trim(),
      enabled: rule ? rule.enabled : true,
      trigger_kind: triggerKind,
      keywords,
      mention_limit: Math.max(1, Math.min(50, Number(mentionLimit) || 5)),
      spam_count: Math.max(2, Math.min(30, Number(spamCount) || 5)),
      spam_window_seconds: Math.max(3, Math.min(120, Number(spamWindow) || 10)),
      check_profiles: triggerKind === "blocked_words" && checkProfiles,
      action_block: actionBlock,
      action_alert_conversation_id: alertChannel || "",
      action_timeout_seconds: Number(timeoutSecs) || 0,
    };
    setSaving(true);
    try {
      const saved = rule
        ? await spacesAPI.updateAutoModRule(spaceId, rule.id, payload)
        : await spacesAPI.createAutoModRule(spaceId, payload);
      notify({ message: rule ? "Rule updated." : "Rule created." });
      onSaved(saved);
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not save rule.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && !saving && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>{rule ? "Edit automatic rule" : "New automatic rule"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Field label="Rule name">
            <Input
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder="Blocked words"
              maxLength={80}
            />
          </Field>
          <Field label="Trigger">
            <OptionSelect
              value={triggerKind}
              onValueChange={(value) => setTriggerKind(value as AutoModTriggerKind)}
              options={[
                { value: "blocked_words", label: "Blocked words" },
                { value: "mention_limit", label: "Too many mentions" },
                { value: "spam_burst", label: "Rapid spam messages" },
              ]}
            />
          </Field>
          {triggerKind === "blocked_words" ? (
            <>
              <Field label="Words or phrases (comma or line separated, * matches anywhere)">
                <Textarea
                  value={keywordsText}
                  onChange={(event) => setKeywordsText(event.target.value)}
                  placeholder="spamlink*, badword"
                  rows={3}
                />
              </Field>
              <div className="flex items-center justify-between gap-3">
                <Text size="control" tone="default">
                  Also check Space nicknames
                </Text>
                <Switch checked={checkProfiles} onCheckedChange={setCheckProfiles} />
              </div>
            </>
          ) : triggerKind === "mention_limit" ? (
            <Field label="Maximum mentions per message">
              <Input
                type="number"
                min={1}
                max={50}
                value={mentionLimit}
                onChange={(event) => setMentionLimit(event.target.value)}
              />
            </Field>
          ) : (
            <div className="grid grid-cols-2 gap-3">
              <Field label="Messages">
                <Input
                  type="number"
                  min={2}
                  max={30}
                  value={spamCount}
                  onChange={(event) => setSpamCount(event.target.value)}
                />
              </Field>
              <Field label="Within seconds">
                <Input
                  type="number"
                  min={3}
                  max={120}
                  value={spamWindow}
                  onChange={(event) => setSpamWindow(event.target.value)}
                />
              </Field>
            </div>
          )}

          <div className="flex items-center justify-between gap-3 pt-1">
            <Text size="control" tone="default">
              Block message from sending
            </Text>
            <Switch checked={actionBlock} onCheckedChange={setActionBlock} />
          </div>
          <Field label="Alert channel (optional)">
            <OptionSelect
              value={alertChannel}
              onValueChange={setAlertChannel}
              options={[
                { value: "", label: "No alert channel" },
                ...channels.map((ch) => ({ value: ch.id, label: `#${ch.title}` })),
              ]}
            />
          </Field>
          <Field label="Time out sender">
            <OptionSelect
              value={timeoutSecs}
              onValueChange={setTimeoutSecs}
              options={[...timeoutOptions]}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={saving} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={saving} onClick={() => void submit()}>
            {rule ? "Update rule" : "Create rule"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
