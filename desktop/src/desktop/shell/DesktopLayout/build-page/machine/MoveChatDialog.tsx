import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  FieldError,
  ListRow,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  Text,
} from "@misty-ui/desktop";
import {
  moveChat,
  moveTargets,
  type MoveResult,
  type MoveTarget,
} from "@misty/work/build/machines";
import { parseHostId, parseRemoteFolder } from "@misty/work/project/remoteFolder";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { errorText } from "@/shared/lib/format";
import {
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { openBranchThere, sameProjectThere } from "./openBranchThere";
import { HostPickerDialog } from "@/desktop/shell/DesktopLayout/build-page/HostPicker";
import {
  continueChatOnDevice,
  inspectStayedBehindFiles,
  type StayedBehindFile,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/elsewhere/deviceHandoff";

const LISTED = 8;

function Names({ names }: { names: readonly string[] }) {
  return (
    <div className="grid gap-1 px-3 py-2">
      {names.slice(0, LISTED).map((name) => (
        <Text key={name} size="meta" wrap>
          {name}
        </Text>
      ))}
      {names.length > LISTED ? (
        <Text size="meta" tone="muted">{`And ${names.length - LISTED} more`}</Text>
      ) : null}
    </div>
  );
}

/** Moves a chat to another of the owner's computers or servers. Only the owner starts this. */
export function MoveChatDialog({
  scope,
  thread,
  open,
  onClose,
}: {
  scope: string;
  thread: BuildThread;
  open: boolean;
  onClose(): void;
}) {
  const currentDeviceId = useCurrentDeviceId();
  const [targets, setTargets] = useState<MoveTarget[]>();
  const [behind, setBehind] = useState<StayedBehindFile[]>([]);
  const [picked, setPicked] = useState("");
  const [moved, setMoved] = useState<{ name: string; result: MoveResult }>();
  /** It left here already, and only its folder on the other computer is missing. Trying again goes on from there. */
  const [left, setLeft] = useState<MoveResult>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [adding, setAdding] = useState(false);
  const [asked, setAsked] = useState(0);
  const { id: conversation, checkoutPath } = thread;

  useEffect(() => {
    if (!open) return;
    let over = false;
    setMoved(undefined);
    setLeft(undefined);
    setPicked("");
    setError("");
    setTargets(undefined);
    void moveTargets({ conversation })
      .then((answer) => {
        if (!over) setTargets(answer.targets);
      })
      .catch((cause: unknown) => {
        if (!over) setError(errorText(cause));
      });
    void inspectStayedBehindFiles({ previousDeviceId: "local", folder: checkoutPath }).then(
      ({ files }) => {
        if (!over) setBehind(files);
      },
    );
    return () => {
      over = true;
    };
  }, [asked, checkoutPath, conversation, open]);

  const target = targets?.find((item) => item.id === picked && item.ready);
  const move = async () => {
    if (!target || busy) return;
    setBusy(true);
    setError("");
    try {
      // Looked for first, so that a chat never leaves for a computer without its project.
      const project =
        target.kind === "computer" ? await sameProjectThere(checkoutPath, target.id) : undefined;
      const result = left ?? (await moveChat({ conversation, target: target.id }));
      setLeft(result);
      const at = project
        ? await openBranchThere({
            checkout: checkoutPath,
            deviceId: target.id,
            folder: project,
            branch: result.branch,
          })
        : result.target;
      const folder = parseRemoteFolder(at);
      const toDeviceId =
        target.kind === "ssh"
          ? (folder?.hostId ?? (parseHostId(target.id) ? target.id : `ssh:${target.id}`))
          : target.id;
      continueChatOnDevice({
        scope,
        sessionId: conversation,
        fromDeviceId: currentDeviceId || "local",
        toDeviceId,
        toDeviceName: target.name,
        previousFolder: checkoutPath,
        ...(folder ? { targetFolder: folder.kind === "device" ? folder.path : at } : {}),
        currentDeviceId,
      });
      if (folder) updateBuildThread(scope, conversation, { checkoutPath: at }, false);
      setMoved({ name: target.name, result });
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const body = () => {
    if (moved)
      return moved.result.left_behind.length ? (
        <RowGroupStack>
          <Text size="control" wrap>
            The chat goes on there. This stayed on this computer.
          </Text>
          <RowGroupSection title="Left behind" count={moved.result.left_behind.length}>
            <Names names={moved.result.left_behind} />
          </RowGroupSection>
        </RowGroupStack>
      ) : (
        <Text size="control" wrap>
          The chat goes on there. Nothing was left behind.
        </Text>
      );
    if (!targets) return error ? null : <PaneLoading label="Looking for your computers" inline />;
    if (!targets.length)
      return (
        <EmptyState
          inline
          explain
          title="No other computer yet"
          line="Sign in to Misty on another computer, or add a Linux server."
        />
      );
    return (
      <RowGroupStack>
        <RowGroupSection title="Move it to">
          {targets.map((item) => (
            <ListRow
              key={item.id}
              label={item.name}
              description={item.ready ? (item.kind === "ssh" ? "Server" : "Computer") : item.why}
              checked={item.id === picked}
              disabled={!item.ready || busy || (Boolean(left) && item.id !== picked)}
              onOpen={() => setPicked(item.id)}
            />
          ))}
        </RowGroupSection>
        {behind.length ? (
          <RowGroupSection
            title="Not committed yet"
            count={behind.length}
            description="What can’t go along is listed after the move."
          >
            <Names names={behind.map((file) => file.path)} />
          </RowGroupSection>
        ) : null}
        <Text size="meta" tone="muted" wrap>
          Your sign-ins, the folder’s variables and programs that run now stay on this computer. The
          other one uses its own sign-in for the agent.
        </Text>
      </RowGroupStack>
    );
  };

  return (
    <>
      <Dialog open={open && !adding} onOpenChange={(next) => !next && !busy && onClose()}>
        <DialogContent size="md">
          <DialogHeader>
            <DialogTitle>{moved ? `Moved to ${moved.name}` : "Move this chat"}</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <div className="grid gap-3">
              {body()}
              {error ? <FieldError message={error} /> : null}
            </div>
          </DialogBody>
          <DialogFooter>
            {moved ? (
              <Button variant="primary" onClick={onClose}>
                Done
              </Button>
            ) : (
              <>
                <Button variant="quiet" disabled={busy} onClick={() => setAdding(true)}>
                  Add a server
                </Button>
                <Button variant="primary" disabled={busy || !target} onClick={() => void move()}>
                  {target ? `Move to ${target.name}` : "Move"}
                </Button>
              </>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <HostPickerDialog
        open={open && adding}
        onClose={() => {
          setAdding(false);
          setAsked((count) => count + 1);
        }}
      />
    </>
  );
}
