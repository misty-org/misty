import { personalAgentsApi } from "./personal_agents_api";
import type { AgentProfile, AgentProfileInput } from "@/shared/schemas";
import {
  BackButton,
  Button,
  ChoiceGroup,
  ChoiceList,
  Field,
  Input,
  Text,
  Textarea,
  useNotice,
} from "@misty/ui";
import { useEffect, useRef, useState } from "react";
import { AgentAvatar } from "./AgentAvatar";
import { AgentAccess, type AgentAccessState } from "./AgentAccess";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { AgentVoicePicker } from "./AgentVoicePicker";

export function AgentSetup(props: {
  access: AgentAccessState;
  onConnections(): void;
  onStatusChange(status: { dirty: boolean; busy: boolean }): void;
  onSaved(id: string, companion?: boolean): Promise<void>;
}) {
  const [step, setStep] = useState(0);
  const [draft, setDraft] = useState<AgentProfileInput>({
    name: "",
    role: "",
    description: "",
    instructions: "",
    icon: "",
    avatar: {},
    reasoning_effort: "",
    enabled: true,
  });
  const [companion, setCompanion] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const createdId = useRef<string | undefined>(undefined);
  const live = useRef(true);
  const headingRef = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const { onStatusChange } = props;
  const dirty = Boolean(
    draft.name ||
    draft.voice ||
    draft.instructions ||
    step,
  );
  useEffect(() => {
    onStatusChange({ dirty, busy });
    return () => onStatusChange({ dirty: false, busy: false });
  }, [dirty, busy, onStatusChange]);
  useEffect(() => {
    headingRef.current?.focus();
  }, [step]);
  const desktop = hasTauriInternals() && /Mac|Win/.test(navigator.platform);
  const finish = async () => {
    if (busy || !draft.name.trim()) return;
    setBusy(true);
    setError("");
    try {
      const id = createdId.current ?? (await personalAgentsApi.save(draft)).id;
      createdId.current = id;
      if (live.current) await props.onSaved(id, companion);
    } catch (reason) {
      if (live.current)
        setError(reason instanceof Error ? reason.message : "Agent setup couldn’t finish.");
    } finally {
      if (live.current) setBusy(false);
    }
  };
  const titles = ["Meet your agent", "Give it context", "Choose where to begin"];
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  return (
    <form
      className="grid gap-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!draft.name.trim()) return;
        if (step < 2) setStep(step + 1);
        else void finish();
      }}
    >
      <header className="grid justify-items-center gap-3 text-center">
        <AgentAvatar agent={{ ...draft, id: "new-agent" } as AgentProfile} large />
        <Text
          bare
          as="h2"
          size="title"
          weight="medium"
          tone="bright"
          ref={headingRef}
          tabIndex={-1}
          className="outline-none"
        >
          {titles[step]}
        </Text>
      </header>
      <ChoiceGroup
        label="Agent setup steps"
        className="justify-self-center"
        value={String(step)}
        onChange={(next) => setStep(Number(next))}
        options={["Identity", "Context", "Start"].map((label, index) => ({
          value: String(index),
          label,
          disabled: busy || (index > 0 && !draft.name.trim()),
          reason: busy ? undefined : "Name your agent first",
        }))}
      />
      <fieldset disabled={busy} className="grid min-w-0 gap-4">
        {step === 0 && (
          <>
            <Field label="Name">
              <Input
                required
                maxLength={80}
                value={draft.name}
                placeholder="Research partner"
                onChange={(e) => setDraft({ ...draft, name: e.target.value })}
              />
            </Field>
            <Field label="Voice">
              <AgentVoicePicker
                name={draft.name}
                voice={draft.voice}
                disabled={busy}
                onChange={(voice) => setDraft({ ...draft, voice })}
              />
            </Field>
            <Field label="Instructions">
              <Textarea
                maxLength={100000}
                value={draft.instructions}
                placeholder="How this agent works, and what it should know about you"
                onChange={(e) => setDraft({ ...draft, instructions: e.target.value })}
              />
            </Field>
          </>
        )}
        {step === 1 && <AgentAccess access={props.access} onConnections={props.onConnections} />}
        {step === 2 && (
          <>
            <ChoiceList
              label="Start with"
              options={[
                {
                  value: "chat",
                  label: "Chat in Misty",
                  description: "Start a conversation with your new agent.",
                },
                {
                  value: "companion",
                  label: "Desktop companion",
                  description: desktop
                    ? "Open voice and computer controls after setup."
                    : "Available in Misty for macOS and Windows.",
                  disabled: !desktop,
                },
              ]}
              selected={[companion ? "companion" : "chat"]}
              onSelect={(value) => setCompanion(value === "companion")}
            />
            <Text size="meta" bare as="p" tone="muted">
              Your agent uses your account’s existing access. You can change companion settings
              anytime.
            </Text>
          </>
        )}
      </fieldset>
      <div className="flex items-center justify-between gap-3">
        {step > 0 ? (
          <BackButton disabled={busy} onClick={() => setStep(step - 1)} />
        ) : (
          <span />
        )}
        <Button type="submit" variant="primary" size="lg" disabled={!draft.name.trim() || busy}>
          {step === 2 ? "Create agent" : "Continue"}
        </Button>
      </div>
    </form>
  );
}
