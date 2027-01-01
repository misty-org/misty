import { useState } from "react";
import { Bell, MapPin, Send, ShieldCheck } from "lucide-react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Text,
  notify,
  renderIcon,
  type IconSource,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import type { SimulatorDevice } from "@features/account/devices-ui/api/simulatorsApi";

function GroupTitle({ icon, title }: { icon: IconSource; title: string }) {
  return (
    <div className="flex items-center gap-1.5">
      <Text bare tone="muted">
        {renderIcon(icon)}
      </Text>
      <Text size="meta" weight="medium">
        {title}
      </Text>
    </div>
  );
}

export function SimulatorSettingsDialog({
  open,
  device,
  onClose,
}: {
  open: boolean;
  device: SimulatorDevice;
  onClose(): void;
}) {
  const [appearance, setAppearance] = useState("unchanged");
  const [textSize, setTextSize] = useState("unchanged");
  const [increaseContrast, setIncreaseContrast] = useState(false);
  const [reduceMotion, setReduceMotion] = useState(false);
  const [lat, setLat] = useState("");
  const [lng, setLng] = useState("");
  const [permBundle, setPermBundle] = useState("");
  const [permService, setPermService] = useState("location");
  const [permAction, setPermAction] = useState("grant");
  const [pushBundle, setPushBundle] = useState("");
  const [pushTitle, setPushTitle] = useState("");
  const [pushBody, setPushBody] = useState("");
  const [busy, setBusy] = useState(false);

  const applySettings = async () => {
    setBusy(true);
    try {
      const parsedLat = lat.trim() ? Number(lat) : undefined;
      const parsedLng = lng.trim() ? Number(lng) : undefined;
      const applied = await invoke<string[]>("devices_simulator_settings_apply", {
        request: {
          platform: device.platform,
          deviceId: device.id,
          appearance: appearance === "unchanged" ? null : appearance,
          textSize: textSize === "unchanged" ? null : textSize,
          increaseContrast: device.platform === "ios_simulator" ? increaseContrast : null,
          reduceMotion: device.platform !== "ios_simulator" ? reduceMotion : null,
          latitude: Number.isFinite(parsedLat) ? parsedLat : null,
          longitude: Number.isFinite(parsedLng) ? parsedLng : null,
          permissionBundleId: permBundle.trim() || null,
          permissionService: permBundle.trim() ? permService : null,
          permissionAction: permBundle.trim() ? permAction : null,
        },
      });
      notify({
        message: applied.length
          ? `Applied: ${applied.join(", ")}`
          : "No settings selected to apply.",
      });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setBusy(false);
    }
  };

  const sendPush = async () => {
    if (!pushBundle.trim() || !pushTitle.trim()) return;
    setBusy(true);
    try {
      const msg = await invoke<string>("devices_simulator_send_push", {
        platform: device.platform,
        deviceId: device.id,
        bundleId: pushBundle.trim(),
        title: pushTitle.trim(),
        body: pushBody.trim(),
      });
      notify({ message: msg });
      setPushTitle("");
      setPushBody("");
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>Simulator settings — {device.name}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-4">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <Field label="Appearance">
                <Select value={appearance} onValueChange={setAppearance}>
                  <SelectTrigger aria-label="Simulator appearance">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="unchanged" label="Unchanged" />
                    <SelectItem value="light" label="Light" />
                    <SelectItem value="dark" label="Dark" />
                  </SelectContent>
                </Select>
              </Field>
              <Field label="Text size">
                <Select value={textSize} onValueChange={setTextSize}>
                  <SelectTrigger aria-label="Simulator text size">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="unchanged" label="Unchanged" />
                    <SelectItem value="small" label="Small" />
                    <SelectItem value="medium" label="Default" />
                    <SelectItem value="large" label="Large" />
                    <SelectItem value="extra-extra-large" label="Extra large" />
                    <SelectItem value="accessibility-large" label="Accessibility large" />
                  </SelectContent>
                </Select>
              </Field>
            </div>

            <div className="flex flex-wrap gap-4">
              <label className="flex cursor-pointer items-center gap-2">
                <Checkbox
                  checked={increaseContrast}
                  onCheckedChange={(v) => setIncreaseContrast(v === true)}
                />
                <Text size="meta">Increase contrast (iOS)</Text>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <Checkbox
                  checked={reduceMotion}
                  onCheckedChange={(v) => setReduceMotion(v === true)}
                />
                <Text size="meta">Reduce motion (Android)</Text>
              </label>
            </div>

            <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
              <GroupTitle icon={MapPin} title="Simulated GPS location" />
              <div className="grid grid-cols-2 gap-2">
                <Input
                  aria-label="Latitude"
                  value={lat}
                  placeholder="Latitude (e.g. 37.7749)"
                  onChange={(e) => setLat(e.target.value)}
                />
                <Input
                  aria-label="Longitude"
                  value={lng}
                  placeholder="Longitude (e.g. -122.4194)"
                  onChange={(e) => setLng(e.target.value)}
                />
              </div>
            </div>

            <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
              <GroupTitle icon={ShieldCheck} title="App permissions" />
              <Input
                aria-label="App bundle identifier"
                value={permBundle}
                placeholder="App bundle / package ID (e.g. com.example.app)"
                onChange={(e) => setPermBundle(e.target.value)}
              />
              <div className="grid grid-cols-2 gap-2">
                <Select value={permService} onValueChange={setPermService}>
                  <SelectTrigger aria-label="Permission service">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="location" label="Location" />
                    <SelectItem value="camera" label="Camera" />
                    <SelectItem value="microphone" label="Microphone" />
                    <SelectItem value="photos" label="Photos" />
                    <SelectItem value="contacts" label="Contacts" />
                    <SelectItem value="notifications" label="Notifications" />
                  </SelectContent>
                </Select>
                <Select value={permAction} onValueChange={setPermAction}>
                  <SelectTrigger aria-label="Permission action">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="grant" label="Grant" />
                    <SelectItem value="revoke" label="Revoke" />
                    <SelectItem value="reset" label="Reset" />
                  </SelectContent>
                </Select>
              </div>
            </div>

            <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
              <GroupTitle icon={Bell} title="Send simulated push notification" />
              <Input
                aria-label="Push app bundle ID"
                value={pushBundle}
                placeholder="App bundle / package ID (e.g. com.example.app)"
                onChange={(e) => setPushBundle(e.target.value)}
              />
              <Input
                aria-label="Push title"
                value={pushTitle}
                placeholder="Notification title"
                onChange={(e) => setPushTitle(e.target.value)}
              />
              <Input
                aria-label="Push body"
                value={pushBody}
                placeholder="Notification body"
                onChange={(e) => setPushBody(e.target.value)}
              />
              <div className="flex justify-end">
                <Button
                  variant="secondary"
                  size="sm"
                  icon={Send}
                  disabled={busy || !pushBundle.trim() || !pushTitle.trim()}
                  onClick={() => void sendPush()}
                >
                  Send push
                </Button>
              </div>
            </div>
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onClose}>
            Close
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void applySettings()}>
            Apply settings
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
