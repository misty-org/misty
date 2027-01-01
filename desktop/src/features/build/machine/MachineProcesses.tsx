import { useEffect, useRef, useState } from "react";
import {
  Button,
  CodeBlock,
  Disclosure,
  EmptyState,
  RowGroupSection,
  Text,
} from "@misty-ui/desktop";
import {
  machineProcesses,
  processOutput,
  stopProcess,
  type MachineProcess,
} from "@misty/agent-kit/build/machines";
import { errorText } from "@shared/lib/format";
import { useMachineAction, useMachineRead, type MachineChat } from "./useMachine";

const KEPT_OUTPUT = 100_000;

function processWords({ state, exit_code: code, ports }: MachineProcess): string {
  if (state === "running") return ports.length ? `Runs on port ${ports.join(", ")}` : "Runs now";
  if (state === "stopped") return "Stopped";
  return code === 0 ? "Finished" : code === null ? "Ended" : `Ended with code ${code}`;
}

/** What a program wrote, read on from where the last answer ended. */
function ProcessOutput({ chat, processId }: { chat: MachineChat; processId: string }) {
  const { conversation, host } = chat;
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [read, setRead] = useState(false);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let over = false;
    let offset = 0;
    let timer: number | undefined;
    const ask = async () => {
      let again = host ? 3_000 : 1_000;
      try {
        const answer = await processOutput({ conversation, process_id: processId, offset }, host);
        if (over) return;
        setRead(true);
        setError("");
        if (answer.text) setText((before) => (before + answer.text).slice(-KEPT_OUTPUT));
        const more = answer.next > offset;
        offset = answer.next;
        if (answer.state !== "running" && !more) return;
        // A long output comes in pieces, one right after the other.
        if (more && answer.state !== "running") again = 50;
      } catch (cause) {
        if (over) return;
        setError(errorText(cause));
        again = 5_000;
      }
      timer = window.setTimeout(() => void ask(), again);
    };
    void ask();
    return () => {
      over = true;
      window.clearTimeout(timer);
    };
  }, [conversation, host, processId]);

  useEffect(() => {
    const box = end.current?.parentElement;
    if (box) box.scrollTop = box.scrollHeight;
  }, [text]);

  if (error && !text)
    return (
      <Text size="caption" tone="danger" wrap>
        {error}
      </Text>
    );
  if (!text)
    return read ? (
      <Text size="caption" tone="muted">
        It hasn’t written anything
      </Text>
    ) : null;
  return (
    <div className="misty-scrollbar-stable max-h-72 overflow-y-auto">
      <CodeBlock code={text} wrap />
      <div ref={end} />
    </div>
  );
}

/** The programs of a chat's computer, each with what it wrote. */
export function MachineProcesses({ chat, live }: { chat: MachineChat; live: boolean }) {
  const { conversation, host } = chat;
  const { data, put } = useMachineRead(
    live ? `processes ${host} ${conversation}` : null,
    () => machineProcesses({ conversation }, host),
    host ? 6_000 : 3_000,
    chat,
  );
  const { busy, run } = useMachineAction();
  const [open, setOpen] = useState<string | null>(null);
  if (!data) return null;
  if (!data.processes.length)
    return (
      <RowGroupSection title="Programs">
        <EmptyState inline title="Nothing has run yet" />
      </RowGroupSection>
    );
  const stop = async (id: string) => {
    const next = await run(() => stopProcess({ conversation, process_id: id }, host));
    if (next) put(next);
  };
  return (
    <RowGroupSection title="Programs" count={data.processes.length}>
      {data.processes.map((item) => (
        <div key={item.id} className="px-3">
          <Disclosure
            kind="row"
            open={open === item.id}
            onOpenChange={(next) => setOpen(next ? item.id : null)}
            title={
              <span className="flex min-w-0 items-baseline justify-between gap-2">
                <Text size="control">{item.label || item.command}</Text>
                <Text
                  size="meta"
                  tone={item.state === "ended" && item.exit_code ? "danger" : "muted"}
                >
                  {processWords(item)}
                </Text>
              </span>
            }
          >
            <div className="grid gap-2">
              {item.label ? <CodeBlock code={item.command} wrap /> : null}
              <ProcessOutput chat={chat} processId={item.id} />
              {item.state === "running" ? (
                <div className="flex justify-end">
                  <Button size="sm" disabled={busy} onClick={() => void stop(item.id)}>
                    Stop
                  </Button>
                </div>
              ) : null}
            </div>
          </Disclosure>
        </div>
      ))}
    </RowGroupSection>
  );
}
