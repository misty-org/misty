import { useState } from "react";
import { Button, Field, OptionSelect, Text } from "@misty/ui";
import { useSpaceWindowStore } from "@/features/app-windows";
import { listLocalAgentDraftTargets, type LocalAgentDraftTarget } from "@/features/agents";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { readWriters, saveWriters, writerId, writerKey, type Writers } from "./source_writers";

export function SourceWriters({ owner }: { owner: string }) {
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId);
  if (!spaceId) return null;
  const scope = writerKey(owner, spaceId);
  return <WriterSettings key={scope} spaceId={spaceId} scope={scope} />;
}

function WriterSettings({ spaceId, scope }: { spaceId: string; scope: string }) {
  const [targets, setTargets] = useState<LocalAgentDraftTarget[]>();
  const [saved, setSaved] = useState<Writers>({});
  const [draft, setDraft] = useState<Writers>({});
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const load = async () => {
    if (busy) return;
    setError("");
    setBusy(true);
    try {
      const [writers, threads] = await Promise.all([
        readWriters(scope),
        listLocalAgentDraftTargets(spaceId),
      ]);
      setDraft(writers);
      setSaved(writers);
      setTargets(threads.filter((target) => target.spaceId === spaceId));
    } catch {
      setError("Couldn’t verify this Space’s private threads. Try again.");
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await saveWriters(scope, saved, draft);
      setSaved(draft);
      setTargets(undefined);
    } catch {
      setError("Couldn’t save these defaults. Reload the threads to check for other changes.");
    } finally {
      setBusy(false);
    }
  };
  const choices = (targets ?? []).map((target) => ({
    value: writerId(target),
    label: target.agentName + " / " + target.threadName,
  }));
  const field = (key: keyof Writers, label: string) => {
    const selected = draft[key];
    const unavailable = selected && !choices.some((choice) => choice.value === selected);
    return (
      <Field label={label}>
        <OptionSelect
          aria-label={label}
          disabled={busy}
          value={selected ?? "ask"}
          onValueChange={(value) =>
            setDraft({ ...draft, [key]: value === "ask" ? undefined : value })
          }
          options={[
            { value: "ask", label: "Choose when drafting" },
            ...choices,
            ...(unavailable
              ? [{ value: selected, label: "Unavailable thread", disabled: true }]
              : []),
          ]}
        />
      </Field>
    );
  };
  return (
    <SettingsRow
      label="Private agent threads"
      description="Choose a writer and guide for this Space on this device. Each draft uses the selected thread’s model. You still review and send it."
      stacked
    >
      <div className="grid min-w-0 flex-1 gap-2">
        {targets && (
          <>
            {field("writer", "Writer thread")}
            {field("guide", "Guide thread")}
            {!targets.length && (
              <Text size="meta" tone="muted" wrap>
                Open a private agent thread in this Space to use it here.
              </Text>
            )}
          </>
        )}
        {error && (
          <Text role="alert" size="meta" tone="danger" wrap>
            {error}
          </Text>
        )}
        <div className="flex flex-wrap gap-2">
          {targets && (
            <Button
              variant="secondary"
              disabled={busy || (draft.writer === saved.writer && draft.guide === saved.guide)}
              onClick={() => void save()}
            >
              Save thread defaults
            </Button>
          )}
          <Button
            variant={targets ? "quiet" : "secondary"}
            disabled={busy}
            onClick={() => void load()}
          >
            {targets ? "Reload threads" : "Choose private threads"}
          </Button>
        </div>
      </div>
    </SettingsRow>
  );
}
