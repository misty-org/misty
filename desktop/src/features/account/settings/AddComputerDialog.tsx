import { useEffect, useRef, useState } from "react";
import { Check, Copy, Laptop, RefreshCw } from "lucide-react";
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
  PaneLoading,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import { currentAPIBase, mistyCloudServer, useServerChoice } from "@/api/deployment/serverChoice";
import type { AccountDeviceRow } from "@/features/account/api/accountTypes";
import { computerDevicesOf, useHostsStore } from "@/features/account/devices/remoteControl";

type OsGuide = "macos" | "windows" | "linux" | "wsl";

function serverOriginOf(apiBase: string): string {
  const raw = apiBase.trim() || mistyCloudServer();
  try {
    return new URL(raw).origin;
  } catch {
    return raw.replace(/\/v1\/?$/, "");
  }
}

function commandsByOs(
  serverOrigin: string,
): Record<OsGuide, { title: string; steps: string; cmd: string }> {
  return {
    macos: {
      title: "macOS desktop or host CLI",
      steps: "Install Misty with Homebrew or the DMG and sign in with the same account.",
      cmd: `brew install --cask misty-org/tap/misty\n# Or CLI host:\nbrew install misty-org/tap/misty-host\nmisty-agents host login --server ${serverOrigin}\nmisty-agents host ensure`,
    },
    windows: {
      title: "Windows (.exe / .msi / Scoop)",
      steps: "Install via Scoop or the Windows installer and sign in with your account.",
      cmd: "scoop bucket add misty https://github.com/misty-org/scoop-bucket\nscoop install misty",
    },
    linux: {
      title: "Headless Linux server (no screen)",
      steps: "Install the host daemon, sign in with a one-time code, and enable systemd linger.",
      cmd: `curl -fsSL https://raw.githubusercontent.com/misty-org/misty/main/packaging/scripts/install-linux-host.sh | MISTY_SERVER=${serverOrigin} sh\nmisty-agents host login --server ${serverOrigin}\nmisty-agents host ensure`,
    },
    wsl: {
      title: "Windows Subsystem for Linux (WSL 2)",
      steps: "Run Misty inside WSL 2 so it registers as its own host separate from Windows.",
      cmd: `curl -fsSL https://raw.githubusercontent.com/misty-org/misty/main/packaging/scripts/install-wsl-host.sh | MISTY_SERVER=${serverOrigin} sh\nmisty-agents host login --server ${serverOrigin} --name "$(hostname) (WSL: \${WSL_DISTRO_NAME:-WSL})"\nmisty-agents host ensure`,
    },
  };
}

export function AddComputerDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const [osTab, setOsTab] = useState<OsGuide>("linux");
  const devices = useHostsStore((s) => s.devices);
  const hostsLoaded = useHostsStore((s) => s.loaded);
  const load = useHostsStore((s) => s.load);
  const serverChoice = useServerChoice((s) => s.choice);
  const initialIdsRef = useRef<Set<string> | null>(null);
  const [detected, setDetected] = useState<AccountDeviceRow | null>(null);

  useEffect(() => {
    if (!open) {
      initialIdsRef.current = null;
      setDetected(null);
      return;
    }
    void load();
    const timer = window.setInterval(() => {
      void load();
    }, 3000);
    return () => window.clearInterval(timer);
  }, [open, load]);

  useEffect(() => {
    if (!open || !hostsLoaded) return;
    const computers = computerDevicesOf(devices);
    if (!initialIdsRef.current) {
      initialIdsRef.current = new Set(computers.map((d) => d.id));
      return;
    }
    const newlyConnected = computers.find(
      (c) => !initialIdsRef.current!.has(c.id) && (c.host_online ?? c.online),
    );
    if (newlyConnected && newlyConnected.id !== detected?.id) {
      setDetected(newlyConnected);
      notify({ message: `Host connected: ${newlyConnected.name || newlyConnected.platform}` });
    }
  }, [detected?.id, devices, hostsLoaded, open]);

  const serverOrigin = serverOriginOf(
    serverChoice?.mode === "server" ? serverChoice.url : currentAPIBase(),
  );
  const guide = commandsByOs(serverOrigin)[osTab];

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <Laptop className="text-tone-blue" aria-hidden="true" />
            <DialogTitle>Add a computer</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          {detected ? (
            <Surface
              tone="faint"
              radius="md"
              className="flex items-center justify-between gap-2 border border-tone-green/40 p-3"
            >
              <div className="flex items-center gap-2">
                <Badge tone="green">
                  <Check aria-hidden="true" />
                  Host connected
                </Badge>
                <Text size="meta" weight="medium">
                  {detected.name || "New computer"} ({detected.platform})
                </Text>
              </div>
              <Button size="sm" variant="primary" onClick={onClose}>
                Done
              </Button>
            </Surface>
          ) : (
            <div className="flex items-center justify-between gap-2">
              <div className="flex min-w-0 items-center gap-2">
                <PaneLoading label="Waiting for a new computer to come online" row />
                <Text size="caption" tone="muted" wrap>
                  Your new computer appears here once it comes online.
                </Text>
              </div>
              <Button size="sm" variant="quiet" icon={RefreshCw} onClick={() => void load()}>
                Check now
              </Button>
            </div>
          )}

          <ChoiceGroup<OsGuide>
            label="Operating system"
            value={osTab}
            onChange={setOsTab}
            options={[
              { value: "linux", label: "Linux server" },
              { value: "macos", label: "macOS" },
              { value: "windows", label: "Windows" },
              { value: "wsl", label: "WSL" },
            ]}
          />

          <div className="flex flex-col gap-2">
            <Text size="meta" weight="medium">
              {guide.title}
            </Text>
            <Text size="caption" tone="muted" wrap>
              {guide.steps}
            </Text>
            <CodeBlock code={guide.cmd} language="bash" />
            <div className="flex justify-end">
              <Button
                size="sm"
                variant="secondary"
                icon={Copy}
                onClick={() => {
                  void navigator.clipboard?.writeText(guide.cmd);
                  notify({ message: "Copied setup commands." });
                }}
              >
                Copy commands
              </Button>
            </div>
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
