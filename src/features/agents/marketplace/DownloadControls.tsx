import { Pause, X } from "lucide-react";
import { Button, IconButton, notify, ProgressPill, RowTools } from "@misty/ui";
import { failureText } from "./explore_index";

const act = (work: () => Promise<unknown>, failed: string) =>
  void work().catch((reason: unknown) =>
    notify({ message: failureText(reason, failed), tone: "error" }),
  );

export function DownloadControls({
  name,
  value,
  paused,
  onPause,
  onResume,
  onStop,
}: {
  name: string;
  value: number | undefined;
  paused: boolean;
  onPause: () => Promise<unknown>;
  onResume: () => Promise<unknown>;
  onStop: () => Promise<unknown>;
}) {
  return (
    <RowTools>
      {paused ? (
        <Button
          variant="get"
          size="sm"
          widthOf={["Get", "Update", "Resume"]}
          onClick={() => act(onResume, `${name} couldn't carry on downloading.`)}
        >
          Resume
        </Button>
      ) : (
        <>
          <ProgressPill
            value={value}
            label={`Downloading ${name}`}
            size="sm"
            widthOf={["Get", "Update", "Resume"]}
          />
          <IconButton
            label="Pause download"
            onClick={() => act(onPause, `${name} couldn't be paused.`)}
          >
            <Pause />
          </IconButton>
        </>
      )}
      <IconButton label="Stop download" onClick={() => act(onStop, `${name} couldn't be stopped.`)}>
        <X />
      </IconButton>
    </RowTools>
  );
}
