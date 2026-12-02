import { useEffect, useState } from "react";
import {
  Button,
  Checkbox,
  DateTimeField,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  Field,
  ListRowSkeleton,
  SettingsRow,
  SettingsSection,
  RowGroupStack,
  Switch,
} from "@misty/ui";
import { disk, type FileInfo } from "@/features/files";
import { messageOf } from "@/features/spaces/file-manager/format";
import { nameOf } from "@/features/spaces/file-manager/model";

const WHO = [
  { label: "Owner", read: 0o400, write: 0o200 },
  { label: "Group", read: 0o040, write: 0o020 },
  { label: "Everyone", read: 0o004, write: 0o002 },
];

function modeOf(text: string): number | null {
  if (!/^[r-][w-][x-][r-][w-][x-][r-][w-][x-]$/.test(text)) return null;
  const bits = [0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001];
  return bits.reduce((mode, bit, index) => (text[index] === "-" ? mode : mode | bit), 0);
}

export function AttributesDialog({ path, onClose }: { path: string; onClose(): void }) {
  const [info, setInfo] = useState<FileInfo | null>(null);
  const [error, setError] = useState("");
  const [mode, setMode] = useState<number | null>(null);
  const [hidden, setHidden] = useState(false);
  const [modified, setModified] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let live = true;
    void disk.info(path).then(
      (found) => {
        if (!live) return;
        setInfo(found);
        setMode(modeOf(found.permissions));
        setHidden(found.entry.hidden && !found.entry.name.startsWith("."));
        setModified(found.entry.modifiedMs);
      },
      (cause) => live && setError(messageOf(cause, "Its attributes couldn't be read.")),
    );
    return () => {
      live = false;
    };
  }, [path]);

  const save = async () => {
    if (!info) return;
    setBusy(true);
    setError("");
    try {
      const at = modified;
      await disk.setAttributes(path, {
        mode: mode ?? undefined,
        modifiedMs:
          at !== null && Math.floor(at / 60000) !== Math.floor(info.entry.modifiedMs / 60000)
            ? at
            : undefined,
        hidden,
      });
      onClose();
    } catch (cause) {
      setError(messageOf(cause, "Its attributes couldn't be changed."));
    } finally {
      setBusy(false);
    }
  };

  const flip = (bit: number, on: boolean) =>
    setMode((now) => (now === null ? now : on ? now | bit : now & ~bit));

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Attributes of “${nameOf(path)}”`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {error && !info ? (
            <ErrorState inline title="Its attributes couldn't be read" line={error} />
          ) : !info ? (
            <ListRowSkeleton label="Reading its attributes" lines={1} />
          ) : (
            <RowGroupStack>
              <SettingsSection title="Shown">
                <SettingsRow label="Hidden">
                  <Switch checked={hidden} onCheckedChange={setHidden} aria-label="Hidden" />
                </SettingsRow>
              </SettingsSection>
              {mode !== null ? (
                <SettingsSection title="Permissions">
                  {WHO.map((who) => (
                    <SettingsRow key={who.label} label={who.label} description="Read, then change">
                      <span className="flex items-center gap-4">
                        <Checkbox
                          aria-label={`${who.label} can read`}
                          checked={(mode & who.read) !== 0}
                          onCheckedChange={(on) => flip(who.read, on === true)}
                        />
                        <Checkbox
                          aria-label={`${who.label} can change`}
                          checked={(mode & who.write) !== 0}
                          onCheckedChange={(on) => flip(who.write, on === true)}
                        />
                      </span>
                    </SettingsRow>
                  ))}
                </SettingsSection>
              ) : null}
              <Field label="Modified" error={error || undefined}>
                <DateTimeField value={modified} onChange={setModified} />
              </Field>
            </RowGroupStack>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" size="lg" disabled={busy || !info} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
