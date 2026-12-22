import { Badge, Button, Input, OptionSelect, Switch } from "@misty/ui";
import { useCallback, useEffect, useState } from "react";
import { DesktopSettingsRow } from "@/features/settings";
import {
  buddyAPI,
  type BuddyBrowserBridgeStatus,
  type BuddyHotkeyConfig,
  type BuddyProactiveSnapshot,
  type BuddyTtsProvider,
  type BuddyTtsState,
} from "./buddy_api";

export function BuddyAdvancedPanel({ onError }: { onError: (msg: string) => void }) {
  const [hotkeys, setHotkeys] = useState<BuddyHotkeyConfig | null>(null);
  const [tts, setTts] = useState<BuddyTtsState | null>(null);
  const [ttsKeyDraft, setTtsKeyDraft] = useState("");
  const [proactive, setProactive] = useState<BuddyProactiveSnapshot | null>(null);
  const [bridge, setBridge] = useState<BuddyBrowserBridgeStatus | null>(null);
  const [copiedToken, setCopiedToken] = useState(false);

  const [acctProvider, setAcctProvider] = useState("gmail");
  const [acctLabel, setAcctLabel] = useState("");
  const [rtName, setRtName] = useState("");
  const [rtDay, setRtDay] = useState("tue");
  const [rtHour, setRtHour] = useState("17");
  const [rtPrompt, setRtPrompt] = useState("");

  const refresh = useCallback(() => {
    void buddyAPI
      .hotkeysGet()
      .then(setHotkeys)
      .catch(() => undefined);
    void buddyAPI
      .ttsGet()
      .then(setTts)
      .catch(() => undefined);
    void buddyAPI
      .proactiveSnapshot()
      .then(setProactive)
      .catch(() => undefined);
    void buddyAPI
      .bridgeStatus()
      .then(setBridge)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  const updateHotkeys = (patch: Partial<BuddyHotkeyConfig>) => {
    if (!hotkeys) return;
    const next = { ...hotkeys, ...patch };
    setHotkeys(next);
    void buddyAPI.hotkeysSet(next).then(setHotkeys, (e) => onError(String(e)));
  };

  const updateTts = (patch: Partial<BuddyTtsState["config"]>) => {
    if (!tts) return;
    const next = { ...tts.config, ...patch };
    setTts({ ...tts, config: next });
    void buddyAPI.ttsSet(next).then(
      (saved) => setTts((prev) => (prev ? { ...prev, config: saved } : prev)),
      (e) => onError(String(e)),
    );
  };

  const saveByoKey = () => {
    if (!tts || tts.config.provider === "local") return;
    const provider = tts.config.provider === "eleven_labs" ? "elevenlabs" : tts.config.provider;
    void buddyAPI
      .ttsSetKey(provider, ttsKeyDraft)
      .then((keys) => {
        setTtsKeyDraft("");
        setTts((prev) => (prev ? { ...prev, keys } : prev));
      })
      .catch((e) => onError(String(e)));
  };

  const copyBridgeToken = () => {
    void buddyAPI
      .bridgeToken()
      .then((tok) => navigator.clipboard?.writeText(tok))
      .then(() => {
        setCopiedToken(true);
        window.setTimeout(() => setCopiedToken(false), 1500);
      })
      .catch((e) => onError(String(e)));
  };

  return (
    <>
      <DesktopSettingsRow
        label="Buddy summon hotkey"
        description="Hold to talk from any app, double-tap to lock the notch island open."
      >
        <div className="flex items-center gap-2">
          <OptionSelect
            aria-label="Buddy summon shortcut"
            className="w-40"
            value={hotkeys?.buddyShortcut ?? "ctrl+option"}
            onValueChange={(v) => updateHotkeys({ buddyShortcut: v })}
            options={[
              { value: "ctrl+option", label: "Ctrl + Option" },
              { value: "ctrl+alt", label: "Ctrl + Alt" },
              { value: "ctrl+shift", label: "Ctrl + Shift" },
              { value: "cmd+option", label: "Cmd + Option" },
              { value: "off", label: "Off" },
            ]}
          />
          <Switch
            aria-label="Enable global Buddy hotkeys"
            checked={Boolean(hotkeys?.enabled ?? true)}
            onCheckedChange={(enabled) => updateHotkeys({ enabled })}
          />
        </div>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Voice-typing hotkey"
        description="Hold to dictate straight into any focused text box (local Whisper auto-detect)."
      >
        <OptionSelect
          aria-label="Global dictation shortcut"
          className="w-40"
          value={hotkeys?.dictationShortcut ?? "right_option"}
          onValueChange={(v) => updateHotkeys({ dictationShortcut: v })}
          options={[
            { value: "right_option", label: "Right Option" },
            { value: "right_alt", label: "Right Alt" },
            { value: "ctrl+option+shift", label: "Ctrl+Opt+Shift" },
            { value: "off", label: "Off" },
          ]}
        />
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Voice output (TTS)"
        description="Local-first (Kokoro/Piper/OS native), with optional BYO cloud voices."
      >
        <OptionSelect
          aria-label="Buddy TTS provider"
          className="w-44"
          value={tts?.config.provider ?? "local"}
          onValueChange={(v) => updateTts({ provider: v as BuddyTtsProvider })}
          options={[
            { value: "local", label: "Local (free)" },
            { value: "openai", label: "OpenAI (BYO key)" },
            { value: "eleven_labs", label: "ElevenLabs (BYO key)" },
            { value: "gemini", label: "Gemini (BYO key)" },
          ]}
        />
      </DesktopSettingsRow>

      {tts && tts.config.provider !== "local" ? (
        <DesktopSettingsRow
          label="Cloud voice API key"
          description="Stored locally in your OS keychain; never sent to Misty servers."
        >
          <div className="flex items-center gap-2">
            <Input
              type="password"
              aria-label="Cloud TTS API key"
              className="w-48"
              value={ttsKeyDraft}
              onChange={(e) => setTtsKeyDraft(e.target.value)}
              placeholder="Paste API key"
            />
            <Button variant="secondary" onClick={saveByoKey}>
              Save key
            </Button>
          </div>
        </DesktopSettingsRow>
      ) : null}

      <DesktopSettingsRow
        label="Live captions"
        description="Show subtitles inside the notch island while Buddy speaks."
      >
        <Switch
          aria-label="Enable live captions"
          checked={Boolean(tts?.config.captionsEnabled ?? true)}
          onCheckedChange={(captionsEnabled) => updateTts({ captionsEnabled })}
        />
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Voice barge-in"
        description="Stop Buddy speaking the instant you start talking."
      >
        <Switch
          aria-label="Enable voice barge-in"
          checked={Boolean(tts?.config.bargeInEnabled ?? true)}
          onCheckedChange={(bargeInEnabled) => updateTts({ bargeInEnabled })}
        />
      </DesktopSettingsRow>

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
        <div className="flex flex-wrap items-center gap-3 text-caption">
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
        <div className="flex flex-wrap items-center gap-2">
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
          {(proactive?.accountSlots ?? []).map((slot) => (
            <button
              key={slot.id}
              type="button"
              onClick={() => void buddyAPI.accountRemove(slot.id).then(setProactive)}
              title="Click to remove"
            >
              <Badge tone="blue">
                {slot.provider}:{slot.label} ×
              </Badge>
            </button>
          ))}
        </div>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Scheduled routines"
        description="Hang recurring plan cards under the notch (always gated by Confirm)."
      >
        <div className="flex flex-wrap items-center gap-2">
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
            className="w-44"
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
          {(proactive?.routines ?? []).map((r) => (
            <button
              key={r.id}
              type="button"
              onClick={() => void buddyAPI.routineRemove(r.id).then(setProactive)}
              title="Click to remove"
            >
              <Badge tone="amber">
                {r.name} ({r.dayRule} {r.hour}:00) ×
              </Badge>
            </button>
          ))}
        </div>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="External browser bridge"
        description="Localhost-only (127.0.0.1:47821) for the MV3 Chrome/Arc/Brave/Edge extension."
      >
        <div className="flex flex-wrap items-center gap-2">
          <Badge tone={bridge?.running ? "green" : "amber"}>
            {bridge?.running ? "Running" : "Stopped"}
          </Badge>
          {!bridge?.running ? (
            <Button
              variant="secondary"
              onClick={() => void buddyAPI.bridgeStart().then(setBridge, (e) => onError(String(e)))}
            >
              Start bridge
            </Button>
          ) : null}
          <Button variant="quiet" onClick={copyBridgeToken}>
            {copiedToken ? "Copied token" : "Copy token"}
          </Button>
          <Button
            variant="quiet"
            onClick={() => void buddyAPI.bridgeRotate().then(setBridge, (e) => onError(String(e)))}
          >
            Rotate
          </Button>
        </div>
      </DesktopSettingsRow>

      <DesktopSettingsRow
        label="Live rendering tests"
        description="Verify KaTeX equations, Mermaid sketch diagrams, rendered PNG cards, and interactive 3D."
      >
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="secondary"
            onClick={() => void buddyAPI.testMath().catch((e) => onError(String(e)))}
          >
            Test Math
          </Button>
          <Button
            variant="secondary"
            onClick={() => void buddyAPI.cardShowDemo("diagram").catch((e) => onError(String(e)))}
          >
            Test Diagram
          </Button>
          <Button
            variant="secondary"
            onClick={() => void buddyAPI.cardShowDemo("image").catch((e) => onError(String(e)))}
          >
            Test Image
          </Button>
          <Button
            variant="secondary"
            onClick={() => void buddyAPI.cardShowDemo("scene3d").catch((e) => onError(String(e)))}
          >
            Test 3D
          </Button>
        </div>
      </DesktopSettingsRow>
    </>
  );
}
