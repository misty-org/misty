import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  PropertyList,
  Text,
  type PropertyListItem,
} from "@misty-ui/desktop";
import { copy } from "./copy";
import type { McpProbePlan } from "./types";

/** Asks before a server that came with a project's own files is started, showing what would run. */
export function McpProbeConfirmDialog({
  plan,
  onClose,
  onConfirm,
}: {
  plan: McpProbePlan | null;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const confirmPlanItems: PropertyListItem[] = plan
    ? [
        ...(plan.command
          ? [
              {
                label: copy.probeConfirmCommand,
                value: [plan.command, ...plan.args].join(" "),
              },
            ]
          : []),
        ...(plan.cwd ? [{ label: copy.probeConfirmCwd, value: plan.cwd }] : []),
        ...(plan.envKeys.length
          ? [
              {
                label: copy.probeConfirmEnv,
                value: plan.envKeys.join(", "),
              },
            ]
          : []),
        ...(plan.url ? [{ label: copy.probeConfirmUrl, value: plan.url }] : []),
        ...(plan.headerKeys.length
          ? [
              {
                label: copy.probeConfirmHeaders,
                value: plan.headerKeys.join(", "),
              },
            ]
          : []),
      ]
    : [];

  return (
    <AlertDialog
      open={plan !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <AlertDialogContent size="md">
        <AlertDialogHeader>
          <AlertDialogTitle>{copy.probeConfirmTitle}</AlertDialogTitle>
          <AlertDialogDescription>{copy.probeConfirmDetail}</AlertDialogDescription>
        </AlertDialogHeader>
        {confirmPlanItems.length > 0 ? (
          <PropertyList layout="info" label="Server launch details" items={confirmPlanItems} />
        ) : (
          <Text size="meta" tone="muted" wrap>
            {copy.probeConfirmUnavailable}
          </Text>
        )}
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction onClick={onConfirm}>{copy.probeConfirmRun}</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
