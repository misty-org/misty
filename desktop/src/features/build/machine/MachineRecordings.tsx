import { useEffect, useRef, useState } from "react";
import { FieldError, ListRow, RowGroupSection, Text } from "@misty-ui/desktop";
import { machineRecordings, type MachineRecording } from "@misty/agent-kit/build/machines";
import { safeTauriAssetUrl } from "@shared/platform/tauri";
import { clock, toMillis } from "./machineWords";
import { useMachineRead, type MachineChat } from "./useMachine";

/** A recording with the steps in it. Picking a step jumps to it. */
function Player({ recording }: { recording: MachineRecording }) {
  const video = useRef<HTMLVideoElement>(null);
  const [at, setAt] = useState(0);
  const [failed, setFailed] = useState(false);
  let current = -1;
  recording.steps.forEach((step, index) => {
    if (step.at_seconds <= at + 0.25) current = index;
  });
  const jump = (seconds: number) => {
    const player = video.current;
    if (!player) return;
    player.currentTime = seconds;
    setAt(seconds);
    void player.play().catch(() => undefined);
  };
  return (
    <div className="grid gap-3">
      <video
        ref={video}
        src={safeTauriAssetUrl(recording.path)}
        controls
        preload="metadata"
        aria-label={recording.label || "Recording"}
        className="w-full rounded-md"
        onTimeUpdate={(event) => setAt(event.currentTarget.currentTime)}
        onLoadedMetadata={() => setFailed(false)}
        onError={() => setFailed(true)}
      />
      {failed ? <FieldError message="This recording can’t be played" /> : null}
      {recording.steps.length ? (
        <RowGroupSection title="Steps" count={recording.steps.length}>
          {recording.steps.map((step, index) => (
            <ListRow
              key={`${step.at_seconds}-${index}`}
              label={step.label}
              selected={index === current}
              trailing={
                <Text bare size="meta" tone="muted">
                  {clock(step.at_seconds)}
                </Text>
              }
              onOpen={() => jump(step.at_seconds)}
            />
          ))}
        </RowGroupSection>
      ) : null}
    </div>
  );
}

export function MachineRecordings({
  chat,
  live,
  again,
}: {
  chat: MachineChat;
  live: boolean;
  /** Goes up when a recording starts or ends, to read the list again. */
  again: number;
}) {
  const { conversation, host } = chat;
  const { data, refresh } = useMachineRead(
    live ? `recordings ${host} ${conversation}` : null,
    () => machineRecordings({ conversation }, host),
    20_000,
    chat,
  );
  useEffect(() => {
    if (again) void refresh();
  }, [again, refresh]);
  const [open, setOpen] = useState<string | null>(null);
  const recordings = data?.recordings ?? [];
  if (!recordings.length) return null;
  const playing = host ? undefined : recordings.find((item) => item.id === open);
  return (
    <>
      {playing ? <Player key={playing.id} recording={playing} /> : null}
      <RowGroupSection
        title="Recordings"
        count={recordings.length}
        description={host ? `They are kept on ${chat.hostName}. Play them there.` : undefined}
      >
        {recordings.map((item) => (
          <ListRow
            key={item.id}
            label={item.label || "Recording"}
            selected={item.id === playing?.id}
            trailing={
              <Text bare size="meta" tone="muted">
                {clock(item.seconds)}
              </Text>
            }
            state={{ kind: "time", at: toMillis(item.started_at) }}
            disabled={Boolean(host)}
            onOpen={() => setOpen((now) => (now === item.id ? null : item.id))}
          />
        ))}
      </RowGroupSection>
    </>
  );
}
