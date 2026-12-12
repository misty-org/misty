import { useState } from "react";
import { Pencil, X } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Button,
  ComposerStatusRow,
  IconButton,
  notify,
} from "@misty/ui";
import { useAccountAvatarUrl, useRemoteDevicesStore } from "@/features/account";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import { EditQueuedDialog } from "./EditQueuedDialog";
import type { ThreadPeople } from "./thread_conversation";
import { claimQueued, editQueued, withdrawQueued } from "./thread_runner";
import { useThreadStore } from "./thread_store";
import type { OpenedQueueEntry, ThreadPlace } from "./thread_types";
import { errorText } from "@/shared/lib/format";

function QueuedFace({ userId, name, version }: { userId: string; name: string; version?: number }) {
  const picture = useAccountAvatarUrl(userId, version ?? 0);
  return (
    <Avatar size="glyph" tone={personTone(userId || name)}>
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback>{personInitials(name)}</AvatarFallback>
    </Avatar>
  );
}

export function ThreadQueueRows({
  place,
  running,
  people,
}: {
  place: ThreadPlace;
  running: boolean;
  people: ThreadPeople;
}) {
  const queue = useThreadStore((state) => state.threads[place.threadId]?.queue);
  const devices = useRemoteDevicesStore((state) => state.devices);
  const [editing, setEditing] = useState<OpenedQueueEntry | null>(null);
  const [claiming, setClaiming] = useState("");
  if (!queue?.length) return null;
  const runHere = async (entry: OpenedQueueEntry) => {
    setClaiming(entry.row.id);
    try {
      await claimQueued(place, place.agentId, entry.row, entry.text);
    } catch (error) {
      notify({
        message: /sender_online/.test(errorText(error))
          ? `${people.nameOf(entry.row.sender_user_id)}'s Misty will run it.`
          : `It couldn't start here: ${errorText(error)}`,
        tone: "error",
      });
    } finally {
      setClaiming("");
    }
  };
  return (
    <>
      <div role="list" aria-label="Queued messages" className="contents">
        {queue.map((entry, index) => {
          const sender = entry.row.sender_user_id;
          const mine = sender === people.me;
          const name = people.nameOf(sender);
          const targetId = entry.row.target_device_id ?? "";
          const targetDevice = targetId ? devices.find((device) => device.id === targetId) : undefined;
          const waitingAsleep = Boolean(targetId && targetDevice && !targetDevice.online);
          const label = waitingAsleep
            ? `Waits for ${targetDevice?.name || "computer"} to wake`
            : mine
              ? "Queued"
              : `Queued by ${name}`;
          return (
            <div key={entry.row.id} role="listitem" className="contents">
              <ComposerStatusRow
                face={<QueuedFace userId={sender} name={name} version={people.versionOf(sender)} />}
                label={label}
                actions={
                  mine ? (
                    <>
                      <IconButton
                        label="Edit queued message"
                        disabled={entry.failed}
                        onClick={() => setEditing(entry)}
                      >
                        <Pencil />
                      </IconButton>
                      <IconButton
                        label="Withdraw queued message"
                        onClick={() =>
                          void withdrawQueued(place, entry).catch((error: unknown) =>
                            notify({ message: errorText(error), tone: "error" }),
                          )
                        }
                      >
                        <X />
                      </IconButton>
                    </>
                  ) : index === 0 && !running && !entry.failed ? (
                    <Button
                      size="sm"
                      disabled={claiming === entry.row.id}
                      onClick={() => void runHere(entry)}
                    >
                      Run it here
                    </Button>
                  ) : undefined
                }
              >
                {entry.failed ? "This message couldn't be opened on this computer." : entry.text}
              </ComposerStatusRow>
            </div>
          );
        })}
      </div>
      {editing ? (
        <EditQueuedDialog
          key={editing.row.id}
          text={editing.text}
          onSave={(text) => editQueued(place, editing, text)}
          onClose={() => setEditing(null)}
        />
      ) : null}
    </>
  );
}
