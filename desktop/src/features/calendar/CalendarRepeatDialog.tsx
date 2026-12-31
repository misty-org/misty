import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@misty-ui/desktop";
import type { RepeatScope } from "./calendarRepeats";

/** Asks how much of a repeating item is moved, resized or deleted. Closing it changes nothing. */
export function CalendarRepeatDialog(props: {
  title: string;
  verb: "Move" | "Change" | "Delete";
  /** Nothing repeats before the one it is about, so the ones that follow are all of them. */
  first: boolean;
  onPick: (scope: RepeatScope) => void;
  onClose: () => void;
}) {
  const pick = (scope: RepeatScope) => () => {
    props.onClose();
    props.onPick(scope);
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : props.onClose())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`${props.verb} a repeating item`}</DialogTitle>
          <DialogDescription>{`${props.title} repeats. Which ones?`}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="quiet" onClick={pick("all")}>
            All
          </Button>
          {props.first ? null : (
            <Button variant="secondary" onClick={pick("following")}>
              This and later
            </Button>
          )}
          <Button variant="primary" autoFocus onClick={pick("one")}>
            Only this one
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
