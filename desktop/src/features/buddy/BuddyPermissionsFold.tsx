import { Check, Mic, MousePointerClick, ScanEye, type LucideIcon } from "lucide-react";
import { Badge, Button, Text } from "@misty/ui";
import type { BuddyPermissionKind } from "./buddy_controls";
import { BuddyFold, BuddyIconLabel } from "./BuddyFold";

function PermissionRow({
  icon,
  label,
  allowed,
  actionLabel,
  onSetUp,
}: {
  icon: LucideIcon;
  label: string;
  allowed: boolean;
  actionLabel: string;
  onSetUp: () => void;
}) {
  return (
    <div className="flex min-h-7 items-center justify-between gap-3">
      <BuddyIconLabel icon={icon}>{label}</BuddyIconLabel>
      {allowed ? (
        <Text bare size="caption" tone="muted" className="inline-flex shrink-0 items-center gap-1">
          <Check aria-hidden className="text-tone-green" />
          Allowed
        </Text>
      ) : (
        <Button size="sm" variant="secondary" onClick={onSetUp}>
          {actionLabel}
        </Button>
      )}
    </div>
  );
}

/** The macOS permissions Buddy needs, each allowed or with a way to set it up. */
export function BuddyPermissionsFold({
  missing,
  open,
  onOpenChange,
  onSetUp,
  onRestart,
}: {
  missing: Record<BuddyPermissionKind, boolean>;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Opens guided setup at one permission, or at the first one missing. */
  onSetUp: (kind?: BuddyPermissionKind) => void;
  onRestart: () => void;
}) {
  const missingCount = Object.values(missing).filter(Boolean).length;
  return (
    <BuddyFold
      title="macOS permissions"
      open={open}
      onOpenChange={onOpenChange}
      state={
        missingCount > 0 ? (
          <Badge tone="amber">{missingCount} missing</Badge>
        ) : (
          <Badge tone="green">All allowed</Badge>
        )
      }
    >
      <PermissionRow
        icon={ScanEye}
        label="Screen Recording"
        allowed={!missing.screenRecording}
        actionLabel="Set up"
        onSetUp={() => onSetUp("screenRecording")}
      />
      <PermissionRow
        icon={MousePointerClick}
        label="Accessibility"
        allowed={!missing.accessibility}
        actionLabel="Set up"
        onSetUp={() => onSetUp("accessibility")}
      />
      <PermissionRow
        icon={Mic}
        label="Microphone"
        allowed={!missing.microphone}
        actionLabel="Allow"
        onSetUp={() => onSetUp("microphone")}
      />
      <div className="flex items-center justify-end gap-2 pt-1">
        {missing.screenRecording ? (
          <Button size="sm" variant="quiet" onClick={onRestart}>
            Restart
          </Button>
        ) : null}
        <Button
          size="sm"
          variant={missingCount > 0 ? "primary" : "secondary"}
          className="flex-1"
          onClick={() => onSetUp()}
        >
          {missingCount > 0 ? "Guided setup" : "Verify permissions"}
        </Button>
      </div>
    </BuddyFold>
  );
}
