import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Text,
} from "@misty/ui";

export interface RunsGoing {
  runs: number;
  terminals: number;
  turns?: number;
  unsure?: boolean;
}

export function keepable({ runs, terminals, unsure }: RunsGoing): boolean {
  return runs > 0 || terminals > 0 || Boolean(unsure);
}

function keptLine({ runs, terminals }: RunsGoing): string {
  const agents = runs === 1 ? "1 agent is working" : `${runs} agents are working`;
  const shells = terminals === 1 ? "1 terminal is open" : `${terminals} terminals are open`;
  if (runs > 0 && terminals > 0)
    return `${agents} and ${shells}. They can keep going after Misty quits.`;
  if (runs > 0) return `${agents}. ${runs === 1 ? "It" : "They"} can keep going after Misty quits.`;
  if (terminals > 0)
    return `${shells}. ${terminals === 1 ? "It" : "They"} can keep going after Misty quits.`;
  return "";
}

export function runsGoingLine(going: RunsGoing): string {
  const turns = going.turns ?? 0;
  const parts = [keptLine(going)];
  if (going.unsure)
    parts.push(
      "Misty couldn't check on its agents. Any that are working can keep going after Misty quits.",
    );
  if (turns > 0)
    parts.push(
      turns === 1
        ? "1 agent's turn in a thread stops when Misty quits."
        : `${turns} agents' turns in threads stop when Misty quits.`,
    );
  return parts.filter(Boolean).join(" ");
}

export function RunsQuitDialog(props: {
  going: RunsGoing;
  busy: boolean;
  onCancel(): void;
  onQuit(runs: "keep" | "stop"): void;
}) {
  const keep = keepable(props.going);
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !props.busy) props.onCancel();
      }}
    >
      <DialogContent size="sm" hideClose>
        <DialogHeader>
          <DialogTitle>{keep ? "Keep agents running?" : "Quit Misty?"}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Text wrap tone="muted">
            {runsGoingLine(props.going)}
          </Text>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={props.busy} onClick={props.onCancel}>
            Cancel
          </Button>
          {keep ? (
            <>
              <Button
                variant="secondary"
                disabled={props.busy}
                onClick={() => props.onQuit("stop")}
              >
                Stop and quit
              </Button>
              <Button variant="primary" disabled={props.busy} onClick={() => props.onQuit("keep")}>
                Keep running
              </Button>
            </>
          ) : (
            <Button variant="primary" disabled={props.busy} onClick={() => props.onQuit("stop")}>
              Quit
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
