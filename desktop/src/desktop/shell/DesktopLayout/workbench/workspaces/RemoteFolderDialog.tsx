import { useCallback, useEffect, useMemo, useState } from "react";
import { ArrowLeft, Folder, FolderGit2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  OptionSelect,
  PaneLoading,
  Text,
  TreeRow,
} from "@misty/ui";
import { computerDevicesOf, useRemoteDevicesStore } from "@/features/account";
import {
  allowSshFolder,
  needsSshSetup,
  resolveProjectTarget,
  SshSetup,
  useRemoteTargetHealth,
} from "@/features/editor";
import { folderOn } from "@misty/work/project/remote_folder";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { HostPickerDialog } from "@/desktop/shell/DesktopLayout/workbench/HostPicker";
import { readHostRemotesStatus } from "@/desktop/shell/DesktopLayout/workbench/ssh_hosts";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import {
  listRemoteFolders,
  useRemoteFolderQuestion,
  type RemoteFolderQuestion,
  type RemoteListing,
} from "./remote_folder_pick";

/** Asks for a folder on another of the person's computers or on an SSH server. */
export function RemoteFolderDialog({ account }: { account: string }) {
  const question = useRemoteFolderQuestion((state) => state.question);
  return question ? (
    <Ask key={question.title + question.hostId} account={account} question={question} />
  ) : null;
}

const ADD_SERVER = "add";

function Ask({ account, question }: { account: string; question: RemoteFolderQuestion }) {
  const devices = useRemoteDevicesStore((state) => state.devices);
  const here = useCurrentDeviceId();
  const [servers, setServers] = useState<string[]>([]);
  const [adding, setAdding] = useState(false);
  const [hostId, setHostId] = useState(question.hostId ?? "");
  const loadServers = useCallback(
    () =>
      readHostRemotesStatus().then(
        (rows) => setServers(rows.filter((row) => !row.local).map((row) => row.name)),
        () => undefined,
      ),
    [],
  );
  useEffect(() => {
    if (question.hostId) return;
    void loadServers();
    void useRemoteDevicesStore.getState().load();
  }, [loadServers, question.hostId]);
  const options = [
    { value: "", label: "Choose a computer", disabled: true },
    ...computerDevicesOf(devices)
      .filter((device) => device.id !== here)
      .map((device) => ({
        value: `device:${device.id}`,
        label: (device.name || "Computer") + (device.online ? "" : " (offline)"),
        disabled: !device.online,
      })),
    ...servers.map((name) => ({ value: `ssh:${name}`, label: `${name} (SSH)` })),
    { value: ADD_SERVER, label: "Add or change SSH servers…" },
  ];
  return (
    <Dialog open onOpenChange={(open) => !open && question.answer()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{question.title}</DialogTitle>
        </DialogHeader>
        {!question.hostId && (
          <Field label="Computer">
            <OptionSelect
              aria-label="Computer"
              value={hostId}
              options={options}
              onValueChange={(next) => (next === ADD_SERVER ? setAdding(true) : setHostId(next))}
            />
          </Field>
        )}
        {hostId ? (
          <Browse key={hostId} account={account} hostId={hostId} question={question} />
        ) : (
          <DialogFooter>
            <Button variant="quiet" onClick={() => question.answer()}>
              Cancel
            </Button>
          </DialogFooter>
        )}
        <HostPickerDialog
          open={adding}
          onClose={() => {
            setAdding(false);
            void loadServers();
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

function Browse({
  account,
  hostId,
  question,
}: {
  account: string;
  hostId: string;
  question: RemoteFolderQuestion;
}) {
  const target = useMemo(() => resolveProjectTarget(hostId, account, "/"), [account, hostId]);
  const health = useRemoteTargetHealth(target);
  const [at, setAt] = useState<string>();
  const [listing, setListing] = useState<RemoteListing>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  useEffect(() => {
    let current = true;
    setBusy(true);
    setError("");
    void listRemoteFolders(account, hostId, at)
      .then(
        (next) => current && setListing(next),
        (cause) => current && setError(failureText(cause)),
      )
      .finally(() => current && setBusy(false));
    return () => {
      current = false;
    };
    // Looked at again once the computer is back or set up.
  }, [account, at, health.online, hostId]);

  const ssh = target.kind === "ssh" ? target.remote : undefined;
  const path = listing?.path;
  const choosable = Boolean(path) && !busy && !error;
  const choose = async () => {
    if (!path) return;
    setBusy(true);
    try {
      question.answer(folderOn(hostId, ssh ? await allowSshFolder(ssh, path) : path));
    } catch (cause) {
      setError(failureText(cause));
      setBusy(false);
    }
  };
  // A new worktree's folder opens only when its parent is open with what is in it.
  const folders = listing?.folders.filter((folder) => folder.whole || !question.parent) ?? [];
  return (
    <>
      <DialogBody className="flex flex-col gap-2">
        {needsSshSetup(health) ? (
          <SshSetup health={health} />
        ) : (
          <>
            {path && (
              <div className="flex min-w-0 items-center gap-2">
                {listing?.up !== undefined && (
                  <Button
                    size="sm"
                    variant="quiet"
                    icon={ArrowLeft}
                    disabled={busy}
                    onClick={() => setAt(listing.up ?? undefined)}
                  >
                    Back
                  </Button>
                )}
                <Text size="meta" tone="muted" wrap>
                  {path}
                </Text>
              </div>
            )}
            <div className="flex max-h-72 min-h-24 flex-col overflow-y-auto">
              {folders.map((folder) => (
                <TreeRow
                  key={folder.path}
                  label={folder.name}
                  full={folder.path}
                  icon={folder.git ? <FolderGit2 /> : <Folder />}
                  dimmed={busy}
                  onOpen={() => setAt(folder.path)}
                />
              ))}
              {listing && !busy && !error && !folders.length && (
                <Text size="meta" tone="muted" wrap>
                  {path
                    ? "No folders inside this one."
                    : `No folders on ${health.label} are open to your other devices. Link one in Misty there, or run “misty-agents host folder allow <folder>” there.`}
                </Text>
              )}
              {listing?.more && (
                <Text size="meta" tone="muted">
                  Only the first folders are shown.
                </Text>
              )}
            </div>
            {busy && <PaneLoading inline label="Loading folders" />}
            {error && <FieldError message={error} />}
            {ssh && path && (
              <Text size="meta" tone="muted" wrap>
                Misty and agents on {ssh} can read and change everything in the folder you choose.
              </Text>
            )}
          </>
        )}
      </DialogBody>
      <DialogFooter>
        <Button variant="quiet" onClick={() => question.answer()}>
          Cancel
        </Button>
        <Button variant="primary" disabled={!choosable} onClick={() => void choose()}>
          Choose this folder
        </Button>
      </DialogFooter>
    </>
  );
}
