import { useState } from "react";
import {
  Button,
  EmptyState,
  Field,
  Input,
  ListRow,
  notify,
  RowGroupSection,
  RowGroupStack,
  Text,
  type RowState,
} from "@misty-ui/desktop";
import {
  machinePreviews,
  startPreview,
  stopPreview,
  type MachinePreview,
} from "@misty/work/build/machines";
import { setBrowserExpanded } from "@/features/agents";
import { chatKey } from "@/features/agents/transcript";
import { useSidePanel } from "@/features/agents";
import { openLocalUrlInBrowser } from "@/features/browser";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { browserAvailable } from "@/shared/platform/os";
import { errorText } from "@/shared/lib/format";
import { commandWords } from "./commandWords";
import { tellFailure, useMachineAction, useMachineRead, type MachineChat } from "./useMachine";

const previewMark: Record<MachinePreview["state"], RowState> = {
  starting: { kind: "working", label: "The app is starting" },
  ready: { kind: "online", label: "Ready to open" },
  stopped: { kind: "none" },
  crashed: { kind: "failed", label: "The app crashed" },
};

function previewWords(item: MachinePreview): string {
  switch (item.state) {
    case "starting":
      return item.why || "The app is starting";
    case "ready":
      return `Ready at ${item.url}`;
    case "stopped":
      return item.why || "Stopped";
    case "crashed":
      return item.why ? `Crashed: ${item.why}` : "Crashed";
  }
}

/** Opens a preview in the chat's own Browser tab. */
function openPreview(conversation: string, url: string): void {
  if (!browserAvailable()) {
    void openExternalLink(url).catch(tellFailure);
    return;
  }
  openLocalUrlInBrowser(url);
  setBrowserExpanded(chatKey(conversation), false);
  useSidePanel.getState().open("browser");
}

/** The apps a chat's computer runs, to open in the Browser. */
export function MachinePreviews({
  chat,
  live,
  on,
}: {
  chat: MachineChat;
  live: boolean;
  /** The computer is on. */
  on: boolean;
}) {
  const { conversation, host } = chat;
  const { data, refresh, put } = useMachineRead(
    live ? `previews ${host} ${conversation}` : null,
    () => machinePreviews({ conversation }, host),
    host ? 5_000 : 2_500,
    chat,
  );
  const { busy, run } = useMachineAction();
  const [command, setCommand] = useState("");
  const [problem, setProblem] = useState("");

  const start = async (choice: { argv?: string[]; port?: number }) => {
    const opened = await run(() => startPreview({ conversation, ...choice }, host));
    if (!opened) return;
    await refresh();
    if (opened.state === "ready" && !host) openPreview(conversation, opened.url);
  };
  const runApp = () => {
    try {
      const argv = commandWords(command);
      setProblem("");
      void start(argv.length ? { argv } : {});
    } catch (error) {
      setProblem(errorText(error));
    }
  };
  const stop = async (item: MachinePreview) => {
    const next = await run(() => stopPreview({ conversation, preview_id: item.id }, host));
    if (!next) return;
    put({ found_ports: data?.found_ports ?? [], previews: next.previews });
    notify({ message: `${item.label || `Port ${item.port}`} stopped` });
  };

  const previews = data?.previews ?? [];
  const shown = new Set(
    previews.filter((item) => item.state !== "stopped").map((item) => item.port),
  );
  const found = (data?.found_ports ?? []).filter((port) => !shown.has(port));
  return (
    <RowGroupStack>
      <div className="grid gap-2">
        <Field
          label="Run the app"
          hint="Leave this empty to use the project’s own way to start"
          error={problem}
        >
          <Input
            value={command}
            placeholder="npm run dev"
            spellCheck={false}
            disabled={!on}
            onChange={(event) => {
              setCommand(event.target.value);
              setProblem("");
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing && on && !busy) runApp();
            }}
          />
        </Field>
        <div className="flex">
          <Button variant="primary" disabled={!on || busy} onClick={runApp}>
            Run
          </Button>
        </div>
      </div>
      {previews.length ? (
        <RowGroupSection
          title="Previews"
          description={host ? `They open in Misty on ${chat.hostName}.` : undefined}
        >
          {previews.map((item) => (
            <ListRow
              key={item.id}
              label={item.label || `Port ${item.port}`}
              description={previewWords(item)}
              state={previewMark[item.state]}
              trailing={
                <>
                  {item.state === "ready" && !host ? (
                    <Button size="sm" onClick={() => openPreview(conversation, item.url)}>
                      Open
                    </Button>
                  ) : null}
                  {item.state === "ready" || item.state === "starting" ? (
                    <Button
                      size="sm"
                      variant="quiet"
                      disabled={busy}
                      onClick={() => void stop(item)}
                    >
                      Stop
                    </Button>
                  ) : null}
                </>
              }
            />
          ))}
        </RowGroupSection>
      ) : data && !found.length ? (
        <EmptyState inline title={on ? "No app runs yet" : "Its computer isn’t on"} />
      ) : null}
      {found.length ? (
        <RowGroupSection title="Ports in use">
          {found.map((port) => (
            <ListRow
              key={port}
              label={`Port ${port}`}
              trailing={
                <Button size="sm" disabled={busy || !on} onClick={() => void start({ port })}>
                  {host ? "Preview" : "Open"}
                </Button>
              }
            />
          ))}
        </RowGroupSection>
      ) : null}
      <Text size="caption" tone="muted" wrap>
        Every chat gets its own ports. iPhone and Mac apps can’t run in here. Use the Simulator
        tool, which runs them on this Mac.
      </Text>
    </RowGroupStack>
  );
}
