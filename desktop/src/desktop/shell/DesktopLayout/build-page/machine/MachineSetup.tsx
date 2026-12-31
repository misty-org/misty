import { useState } from "react";
import {
  Badge,
  Button,
  CodeBlock,
  Disclosure,
  EmptyState,
  notify,
  RowGroupSection,
  Text,
} from "@misty-ui/desktop";
import {
  approveSetup,
  rebuildSetup,
  restoreSetup,
  setupInfo,
  type SetupInfo,
  type SetupVersion,
} from "@misty/work/build/machines";
import { RepoScriptsDialog } from "@/desktop/shell/DesktopLayout/build-page/RepoScriptsDialog";
import { formatBytes } from "@/shared/lib/format";
import { toMillis } from "./machineWords";
import { useMachineAction, useMachineRead, type MachineChat } from "./useMachine";

const day = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

function versionWords(item: SetupVersion): string {
  if (item.state === "building") return "Setup is running";
  if (item.state === "failed") return "Setup failed";
  const made = `Made ${day.format(toMillis(item.created_at))}`;
  return item.bytes ? `${made}, ${formatBytes(item.bytes)}` : made;
}

/** What gets a chat's computer ready before its agent runs commands, and the saved results new chats start from. */
export function MachineSetup({
  chat,
  scope,
  live,
}: {
  chat: MachineChat;
  scope: string;
  live: boolean;
}) {
  const { folder, host } = chat;
  const { data, error, put, refresh } = useMachineRead(
    live ? `setup ${host} ${folder}` : null,
    () => setupInfo(folder, host),
    host ? 8_000 : 4_000,
    { host, folder },
  );
  const { busy, run } = useMachineAction();
  const [writing, setWriting] = useState(false);
  if (!data)
    return error ? (
      <Text size="meta" tone="danger" wrap>
        {error}
      </Text>
    ) : null;

  const change = async (work: () => Promise<SetupInfo>) => {
    const next = await run(work);
    if (next) put(next);
    return Boolean(next);
  };
  const building = data.versions.some((item) => item.state === "building");
  const stale = data.versions.some((item) => item.current && item.outdated);
  const inUse = data.versions.find((item) => item.current);
  const restore = async (version: number) => {
    if (!(await change(() => restoreSetup(folder, version, host)))) return;
    notify({
      message: `New chats start from version ${version}`,
      action: inUse
        ? {
            label: "Undo",
            onSelect: () => void change(() => restoreSetup(folder, inUse.version, host)),
          }
        : undefined,
    });
  };
  const editor = (
    <RepoScriptsDialog
      open={writing}
      scope={scope}
      repoPath={folder}
      repoName={folder.split(/[\\/]/).filter(Boolean).pop() ?? folder}
      onClose={() => {
        setWriting(false);
        void refresh();
      }}
    />
  );

  if (!data.commands.length)
    return (
      <RowGroupSection title="Setup">
        <EmptyState
          inline
          explain
          title="This folder has no setup"
          line={
            host
              ? `Add setup commands to its misty.json on ${chat.hostName}.`
              : "Commands that install what the project needs run once. New chats start from the result."
          }
          action={
            host
              ? undefined
              : {
                  label: "Write setup commands",
                  variant: "secondary",
                  onClick: () => setWriting(true),
                }
          }
        />
        {editor}
      </RowGroupSection>
    );

  return (
    <>
      <RowGroupSection
        title="Setup"
        description={
          data.approved
            ? `From ${data.file}`
            : `From ${data.file}. These commands run only after you allow them.`
        }
        action={
          host ? undefined : { label: "Edit", showLabel: true, onSelect: () => setWriting(true) }
        }
      >
        <div className="grid gap-2 p-2">
          <CodeBlock code={data.commands.join("\n")} wrap />
          <div className="flex justify-end gap-2">
            {data.approved ? (
              <Button
                size="sm"
                disabled={busy || building}
                onClick={() => void change(() => rebuildSetup(folder, host))}
              >
                {data.versions.length ? "Run setup again" : "Run setup"}
              </Button>
            ) : host ? (
              <Text size="caption" tone="muted" wrap>
                {`Read and allow them on ${chat.hostName}.`}
              </Text>
            ) : (
              <Button
                size="sm"
                variant="primary"
                disabled={busy}
                // Exactly what is on screen is allowed, so a change made meanwhile is refused.
                onClick={() => void change(() => approveSetup(folder, data.commands))}
              >
                Allow these commands
              </Button>
            )}
          </div>
        </div>
      </RowGroupSection>
      {data.versions.length ? (
        <RowGroupSection
          title="Saved setups"
          count={data.versions.length}
          description={
            stale
              ? "The setup changed since the one in use was made. Run it again to use the change."
              : "New chats start from the one in use."
          }
        >
          {data.versions.map((item) => (
            <div key={item.version} className="px-3">
              <Disclosure
                kind="row"
                title={
                  <span className="flex min-w-0 items-center justify-between gap-2">
                    <span className="flex min-w-0 items-center gap-2">
                      <Text size="control">{`Version ${item.version}`}</Text>
                      {item.current ? <Badge>In use</Badge> : null}
                      {item.outdated ? <Badge>Out of date</Badge> : null}
                    </span>
                    <Text size="meta" tone={item.state === "failed" ? "danger" : "muted"}>
                      {versionWords(item)}
                    </Text>
                  </span>
                }
              >
                <div className="grid gap-2">
                  {item.log ? (
                    <div className="misty-scrollbar-stable max-h-72 overflow-y-auto">
                      <CodeBlock code={item.log} wrap />
                    </div>
                  ) : (
                    <Text size="caption" tone="muted">
                      It wrote nothing
                    </Text>
                  )}
                  {item.state === "ready" && !item.current ? (
                    <div className="flex justify-end">
                      <Button size="sm" disabled={busy} onClick={() => void restore(item.version)}>
                        Use this version
                      </Button>
                    </div>
                  ) : null}
                </div>
              </Disclosure>
            </div>
          ))}
        </RowGroupSection>
      ) : null}
      {editor}
    </>
  );
}
