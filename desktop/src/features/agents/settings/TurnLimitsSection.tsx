import { useMemo, useState } from "react";
import { ChoiceGroup, InlineLink, Input, PaneLoading } from "@misty-ui/desktop";
import {
  DesktopSettingsRow as Row,
  openSettings,
  useDevicePreferences,
  useSettingsStore,
} from "@/features/settings";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import {
  AUTO_WAIT_CAP_OPTIONS,
  setMaxWaitMs,
  useModelRoutingConfig,
} from "@/features/agents/routing";

import { resolveNestedWorkerMaxDepth } from "@/features/agents/runs/local-run/workerLimits";

const depth = { key: "nested_worker_max_depth", label: "Nested worker depth" };
const depths = ["1", "2", "3", "4"].map((value) => ({ value, label: value }));

const resume = { key: "resume_after_limit", label: "Send again once a usage limit resets" };
const maxWait = { key: "max_resume_wait_ms", label: "Maximum wait for limit reset" };
const tokens = { key: "turn_token_cap", label: "Stop a turn past this many tokens", most: 1e8 };
const cost = {
  key: "turn_cost_cap_usd",
  label: "Stop a turn past this cost in US dollars",
  most: 1e4,
};

function readNumber(text: string, most: number): number | null {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  const value = Number(trimmed);
  if (!Number.isFinite(value) || value < 0 || value > most) return null;
  return value;
}

function CapField(props: {
  most: number;
  label: string;
  value: number;
  disabled: boolean;
  whole: boolean;
  onCommit: (value: number) => void;
}) {
  const [draft, setDraft] = useState<string>();
  const shown = draft ?? (props.value ? String(props.value) : "");
  const commit = () => {
    if (draft === undefined) return;
    const value = readNumber(draft, props.most);
    setDraft(undefined);
    if (value === null) return;
    const next = props.whole ? Math.round(value) : Math.round(value * 100) / 100;
    if (next !== props.value) props.onCommit(next);
  };
  return (
    <Input
      aria-label={props.label}
      inputMode={props.whole ? "numeric" : "decimal"}
      placeholder="No cap"
      className="w-36"
      value={shown}
      disabled={props.disabled}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === "Enter") commit();
        if (event.key === "Escape") setDraft(undefined);
      }}
    />
  );
}

export function TurnLimitsSection() {
  const store = useSettingsStore();
  const ready = useDevicePreferences((state) => state.ready);
  const { config: routingConfig } = useModelRoutingConfig();
  const waitCapOptions = useMemo(
    () =>
      AUTO_WAIT_CAP_OPTIONS.map((option) => ({
        value: String(option.ms),
        label: option.label,
      })),
    [],
  );
  if (!store.settings)
    return (
      <Row label={resume.label}>
        <PaneLoading label={resume.label} row />
      </Row>
    );
  const section = store.settings.document.agent as Record<string, unknown> | undefined;
  const number = (key: string) => {
    const value = section?.[key];
    return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;
  };
  const disabled = store.working || !ready;
  const save = (key: string, next: boolean | number) => store.updateSetting("agent", key, next);
  return (
    <>
      <Row
        label={resume.label}
        description={
          <>
            Waits for a usage limit to reset and continues the turn automatically on this computer,
            both in threads and in background runs (up to 7 days). Configure fallback steps in{" "}
            <InlineLink onClick={() => openSettings("agents-behavior", "Model routing")}>
              Model routing
            </InlineLink>
            .
          </>
        }
      >
        <SwitchControl
          checked={section?.[resume.key] === true}
          disabled={disabled}
          onChange={(next) => save(resume.key, next)}
        />
      </Row>
      <Row
        label={maxWait.label}
        description="Longest time a rate-limited thread waits automatically before notifying you instead (up to 7 days)."
      >
        <DropdownControl
          value={String(routingConfig.maxWaitMs)}
          label={maxWait.label}
          options={waitCapOptions}
          disabled={disabled}
          onValueChange={(value) => {
            const ms = Number(value);
            if (!Number.isFinite(ms) || ms <= 0) return;
            setMaxWaitMs(ms);
            void save(maxWait.key, ms);
          }}
        />
      </Row>
      <Row
        label={depth.label}
        description="Choose how many levels of workers new runs can start on this computer. At 1, only the original agent can start workers. Each nested launch needs your approval."
      >
        <ChoiceGroup
          label={depth.label}
          value={String(resolveNestedWorkerMaxDepth(section?.[depth.key]))}
          options={depths}
          disabled={disabled}
          onChange={(value) => save(depth.key, Number(value))}
        />
      </Row>
      <Row label={tokens.label} description="Claude Code and Codex, which count a turn as it runs.">
        <CapField
          most={tokens.most}
          label={tokens.label}
          value={number(tokens.key)}
          disabled={disabled}
          whole
          onCommit={(next) => save(tokens.key, next)}
        />
      </Row>
      <Row label={cost.label} description="Claude Code, the one engine that reports its cost.">
        <CapField
          most={cost.most}
          label={cost.label}
          value={number(cost.key)}
          disabled={disabled}
          whole={false}
          onCommit={(next) => save(cost.key, next)}
        />
      </Row>
    </>
  );
}
