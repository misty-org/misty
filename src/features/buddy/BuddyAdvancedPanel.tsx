import { Badge, Button, Input, OptionSelect, Switch } from "@misty/ui";
import { useCallback, useEffect, useState } from "react";
import { DesktopSettingsRow } from "@/features/settings";
import {
  buddyAPI,
  type BuddyBrowserBridgeStatus,
  type BuddyHotkeyConfig,
  type BuddyTtsProvider,
  type BuddyTtsState,
} from "./buddy_api";
import { BuddyProactiveSettings } from "./BuddyProactiveSettings";

export function BuddyAdvancedPanel({ onError }: { onError: (msg: string) => void }) {
  const [hotkeys, setHotkeys] = useState<BuddyHotkeyConfig | null>(null);
  const [tts, setTts] = useState<BuddyTtsState | null>(null);
  const [ttsKeyDraft, setTtsKeyDraft] = useState("");
  const [bridge, setBridge] = useState<BuddyBrowserBridgeStatus | null>(null);
  const [copiedToken, setCopiedToken] = useState(false);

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

      <BuddyProactiveSettings onError={onError} />

      <DesktopSettingsRow
        label="External browser bridge"
        description="Localhost-only (127.0.0.1:47821) for the MV3 Chrome/Arc/Brave/Edge extension."
      >
        <div className="flex items-center gap-2">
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
        stacked
      >
        <div className="flex items-center gap-2">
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
