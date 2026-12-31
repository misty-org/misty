import {
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@misty-ui/desktop";
import { answerAsk, askTitle, usePermissionAsks } from "./permissions";

/** Asks for the open page. A page in the background waits until its tab is shown. */
export function PermissionDialog({ view }: { view: string }) {
  const ask = usePermissionAsks((state) => state.asks.find((item) => view && item.id === view));
  if (!ask) return null;
  return (
    <Dialog key={ask.askId} open onOpenChange={(open) => !open && answerAsk(ask.askId, "dismiss")}>
      <DialogContent size="sm" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{askTitle(ask)}</DialogTitle>
        </DialogHeader>
        <DialogFooter>
          <Button variant="quiet" onClick={() => answerAsk(ask.askId, "block")}>
            Block
          </Button>
          <Button variant="primary" onClick={() => answerAsk(ask.askId, "allow")}>
            Allow
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
