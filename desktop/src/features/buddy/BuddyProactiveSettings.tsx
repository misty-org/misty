import { Button, IconButton, Input, OptionSelect, Switch } from "@misty-ui/desktop";
import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { DesktopSettingsRow } from "@/features/settings";
import { buddyAPI, type BuddyProactiveSnapshot } from "./buddyApi";

/** What Buddy looks through on its own: its morning scan, sources, accounts and routines. */
export function BuddyProactiveSettings({ onError }: { onError: (msg: string) => void }) {
  const [proactive, setProactive] = useState<BuddyProactiveSnapshot | null>(null);
  const [acctProvider, setAcctProvider] = useState("gmail");
  const [acctLabel, setAcctLabel] = useState("");
  const [rtName, setRtName] = useState("");
  const [rtDay, setRtDay] = useState("tue");
  const [rtHour, setRtHour] = useState("17");
  const [rtPrompt, setRtPrompt] = useState("");

  useEffect(() => {
    void buddyAPI
      .proactiveSnapshot()
      .then(setProactive)
      .catch(() => undefined);
  }, []);

  return (
    <>
      <DesktopSettingsRow
        label="Morning proactive scan"
        description="Shows yellow notepad plan cards under the notch; nothing runs until you click Confirm."
      >
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            onClick={() =>
              void buddyAPI.proactiveScan().then(setProactive, (e) => onError(String(e)))
            }
          >
            Scan now
          </Button>
          <Switch
            aria-label="Enable morning proactive scan"
            checked={Boolean(proactive?.morningScanEnabled)}
            onCheckedChange={(morningScanEnabled) =>
              void buddyAPI.proactiveUpdate({ morningScanEnabled }).then(setProactive)
            }
          />
        </div>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Proactive sources"
        description="Opt in individually to connected apps, local Tasks/Workspaces, or web briefs."
      >
        <div className="flex items-center gap-3 text-caption">
          <label className="flex items-center gap-1.5">
            <Switch
              aria-label="Scan connected apps"
              checked={Boolean(proactive?.sources.connectedApps)}
              onCheckedChange={(connectedApps) =>
                proactive &&
                void buddyAPI
                  .proactiveUpdate({ sources: { ...proactive.sources, connectedApps } })
                  .then(setProactive)
              }
            />
            <span>Apps</span>
          </label>
          <label className="flex items-center gap-1.5">
            <Switch
              aria-label="Scan Tasks and Workspaces"
              checked={Boolean(proactive?.sources.tasksWorkspaces ?? true)}
              onCheckedChange={(tasksWorkspaces) =>
                proactive &&
                void buddyAPI
                  .proactiveUpdate({ sources: { ...proactive.sources, tasksWorkspaces } })
                  .then(setProactive)
              }
            />
            <span>Workspaces</span>
          </label>
          <label className="flex items-center gap-1.5">
            <Switch
              aria-label="Scan Web briefs"
              checked={Boolean(proactive?.sources.webSearch)}
              onCheckedChange={(webSearch) =>
                proactive &&
                void buddyAPI
                  .proactiveUpdate({ sources: { ...proactive.sources, webSearch } })
                  .then(setProactive)
              }
            />
            <span>Web</span>
          </label>
        </div>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Multi-account connectors"
        description="Label separate Work and Personal accounts for proactive scans and routines."
      >
        <div className="flex items-center gap-2">
          <OptionSelect
            aria-label="Account provider"
            className="w-28"
            value={acctProvider}
            onValueChange={setAcctProvider}
            options={[
              { value: "gmail", label: "Gmail" },
              { value: "calendar", label: "Calendar" },
              { value: "linear", label: "Linear" },
              { value: "notion", label: "Notion" },
            ]}
          />
          <Input
            aria-label="Account label"
            className="w-28"
            value={acctLabel}
            onChange={(e) => setAcctLabel(e.target.value)}
            placeholder="Work"
          />
          <Button
            variant="secondary"
            onClick={() => {
              if (!acctLabel.trim()) return;
              void buddyAPI
                .accountUpsert({
                  id: "",
                  provider: acctProvider,
                  label: acctLabel.trim(),
                  enabled: true,
                })
                .then(
                  (snap) => {
                    setProactive(snap);
                    setAcctLabel("");
                  },
                  (e) => onError(String(e)),
                );
            }}
          >
            Add
          </Button>
        </div>
      </DesktopSettingsRow>

      {(proactive?.accountSlots ?? []).map((slot) => (
        <DesktopSettingsRow key={slot.id} label={slot.label} description={slot.provider} indent>
          <IconButton
            size="sm"
            label={`Remove ${slot.provider}:${slot.label}`}
            onClick={() => void buddyAPI.accountRemove(slot.id).then(setProactive)}
          >
            <X />
          </IconButton>
        </DesktopSettingsRow>
      ))}

      <DesktopSettingsRow
        label="Scheduled routines"
        description="Hang recurring plan cards under the notch (always gated by Confirm)."
        stacked
      >
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <Input
            aria-label="Routine name"
            className="w-32"
            value={rtName}
            onChange={(e) => setRtName(e.target.value)}
            placeholder="Inbox check"
          />
          <OptionSelect
            aria-label="Routine day"
            className="w-24"
            value={rtDay}
            onValueChange={setRtDay}
            options={[
              { value: "daily", label: "Daily" },
              { value: "weekdays", label: "Weekdays" },
              { value: "mon", label: "Mon" },
              { value: "tue", label: "Tue" },
              { value: "wed", label: "Wed" },
              { value: "thu", label: "Thu" },
              { value: "fri", label: "Fri" },
            ]}
          />
          <Input
            aria-label="Routine hour"
            className="w-16"
            value={rtHour}
            onChange={(e) => setRtHour(e.target.value)}
            placeholder="17"
          />
          <Input
            aria-label="Routine prompt"
            className="min-w-0 flex-1"
            value={rtPrompt}
            onChange={(e) => setRtPrompt(e.target.value)}
            placeholder="Summarize unread mail"
          />
          <Button
            variant="secondary"
            onClick={() => {
              if (!rtName.trim() || !rtPrompt.trim()) return;
              void buddyAPI
                .routineUpsert({
                  id: "",
                  name: rtName.trim(),
                  dayRule: rtDay,
                  hour: Math.max(0, Math.min(23, Number(rtHour) || 9)),
                  minute: 0,
                  prompt: rtPrompt.trim(),
                  enabled: true,
                })
                .then(
                  (snap) => {
                    setProactive(snap);
                    setRtName("");
                    setRtPrompt("");
                  },
                  (e) => onError(String(e)),
                );
            }}
          >
            Add
          </Button>
        </div>
      </DesktopSettingsRow>

      {(proactive?.routines ?? []).map((routine) => (
        <DesktopSettingsRow
          key={routine.id}
          label={routine.name}
          description={`${routine.dayRule} ${routine.hour}:00`}
          indent
        >
          <IconButton
            size="sm"
            label={`Remove ${routine.name}`}
            onClick={() => void buddyAPI.routineRemove(routine.id).then(setProactive)}
          >
            <X />
          </IconButton>
        </DesktopSettingsRow>
      ))}
    </>
  );
}
