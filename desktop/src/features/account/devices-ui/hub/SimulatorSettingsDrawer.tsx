import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Bot, CopyPlus, Keyboard, Power, SlidersHorizontal } from "lucide-react";
import {
  ActionBar,
  Badge,
  Button,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Text,
  notify,
  type ActionBarItem,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";
import type { SimulatorDevice } from "@features/account/devices-ui/api/simulatorsApi";
import { SimulatorSettingsDialog } from "./SimulatorSettingsDialog";

interface SimulatorAgentActivity {
  udid: string;
  agentLabel: string;
  action: string;
  timestampMs: number;
}

export function SimulatorAgentBadge({ deviceId }: { deviceId?: string }) {
  const [activity, setActivity] = useState<SimulatorAgentActivity | null>(null);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    const matchItem = (item: SimulatorAgentActivity) =>
      !deviceId || item.udid === deviceId || item.udid === "booted";

    void invoke<SimulatorAgentActivity[]>("devices_simulator_agent_activity")
      .then((list) => {
        if (!active) return;
        const found = list.find(matchItem);
        if (found) setActivity(found);
      })
      .catch(() => undefined);

    void listen<SimulatorAgentActivity>("misty:simulator-agent-activity", (ev) => {
      if (active && ev.payload && matchItem(ev.payload)) {
        setActivity(ev.payload);
      }
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    });

    const expiry = window.setInterval(() => {
      setActivity((cur) => (cur && Date.now() - cur.timestampMs > 30_000 ? null : cur));
    }, 5_000);

    return () => {
      active = false;
      unlisten?.();
      window.clearInterval(expiry);
    };
  }, [deviceId]);

  if (!activity) return null;
  return (
    <div className="flex items-center gap-1.5 px-3 py-1">
      <Badge tone="blue">
        <Bot aria-hidden="true" />
        {activity.agentLabel}: {activity.action}
      </Badge>
    </div>
  );
}

export function SimulatorExtraControlsBar({
  selected,
  onCloned,
}: {
  selected?: SimulatorDevice;
  onCloned?: () => void;
}) {
  const [typeText, setTypeText] = useState("");
  const [typing, setTyping] = useState(false);
  const [cloning, setCloning] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [idleMinutes, setIdleMinutes] = useState<string>("off");

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let active = true;
    void invoke<{ idleMinutes?: number | null }>("devices_simulator_idle_policy_get")
      .then((policy) => {
        if (active) setIdleMinutes(policy.idleMinutes ? String(policy.idleMinutes) : "off");
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  if (!hasTauriInternals() || !selected) return null;
  const booted = selected.state === "booted";
  const isVirtual =
    selected.platform === "ios_simulator" || selected.platform === "android_emulator";

  const sendText = async () => {
    const clean = typeText.trim();
    if (!clean || typing) return;
    setTyping(true);
    try {
      const msg = await invoke<string>("devices_simulator_type_text", {
        platform: selected.platform,
        deviceId: selected.id,
        text: clean,
      });
      setTypeText("");
      notify({ message: msg || "Typed text on device." });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setTyping(false);
    }
  };

  const bootClone = async () => {
    if (cloning) return;
    setCloning(true);
    try {
      await invoke<string>("devices_simulator_clone_boot", {
        platform: selected.platform,
        deviceId: selected.id,
        copyName: `${selected.name} Copy`,
      });
      notify({ message: `Booted cloned copy of ${selected.name}.` });
      onCloned?.();
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setCloning(false);
    }
  };

  const changeIdlePolicy = (val: string) => {
    setIdleMinutes(val);
    const parsed = val === "off" ? null : Number(val);
    void invoke("devices_simulator_idle_policy_set", { idleMinutes: parsed })
      .then(() =>
        notify({
          message: parsed
            ? `Idle simulators will power off after ${parsed} minutes.`
            : "Simulator idle power-off disabled.",
        }),
      )
      .catch((cause) =>
        notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) }),
      );
  };

  const controls: ActionBarItem[] = [];
  if (selected.platform === "ios_simulator")
    controls.push({
      id: "clone",
      icon: CopyPlus,
      label: "Boot another copy",
      priority: 1,
      disabled: cloning,
      onSelect: () => void bootClone(),
    });
  if (isVirtual)
    controls.push({
      id: "settings",
      icon: SlidersHorizontal,
      label: "Simulator settings…",
      priority: 2,
      disabled: !booted,
      onSelect: () => setSettingsOpen(true),
    });

  return (
    <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] bg-row-hover/40 px-3 py-2">
      <SimulatorAgentBadge deviceId={selected.id} />
      {booted ? (
        <form
          className="flex items-center gap-1.5"
          onSubmit={(e) => {
            e.preventDefault();
            void sendText();
          }}
        >
          <Input
            aria-label="Type text into simulator"
            value={typeText}
            placeholder="Type text into simulator…"
            disabled={typing}
            onChange={(e) => setTypeText(e.target.value)}
          />
          <Button
            type="submit"
            variant="secondary"
            size="sm"
            icon={Keyboard}
            disabled={typing || !typeText.trim()}
          >
            Type
          </Button>
        </form>
      ) : null}
      <ActionBar
        label="Simulator controls"
        size="sm"
        items={controls}
        end={
          <Text as="div" bare tone="muted" className="flex items-center gap-1.5">
            <Power aria-hidden="true" />
            <Select value={idleMinutes} onValueChange={changeIdlePolicy}>
              <SelectTrigger aria-label="Idle power-off" className="w-36">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="off" label="Idle off: Never" />
                <SelectItem value="15" label="Idle off: 15 min" />
                <SelectItem value="30" label="Idle off: 30 min" />
                <SelectItem value="60" label="Idle off: 60 min" />
              </SelectContent>
            </Select>
          </Text>
        }
      />

      <SimulatorSettingsDialog
        open={settingsOpen}
        device={selected}
        onClose={() => setSettingsOpen(false)}
      />
    </div>
  );
}
