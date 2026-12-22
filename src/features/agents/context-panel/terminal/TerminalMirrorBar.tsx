import { Button, FramedBar, Separator, Text } from "@misty/ui";
import { Keyboard } from "lucide-react";

export function TerminalMirrorBar({ onTakeControl }: { onTakeControl(): void }) {
  return (
    <>
      <FramedBar
        size="tools"
        className="gap-1 px-2"
        start={
          <Text size="meta" tone="muted">
            Read only
          </Text>
        }
      >
        <Button variant="secondary" size="sm" icon={Keyboard} onClick={onTakeControl}>
          Take control
        </Button>
      </FramedBar>
      <Separator />
    </>
  );
}
