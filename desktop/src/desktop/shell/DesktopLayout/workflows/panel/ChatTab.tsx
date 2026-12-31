import { useEffect, useRef, useState } from "react";
import {
  EmptyState,
  MessageComposer,
  MessageComposerSend,
  StateMark,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { PreviewMarkdown } from "@/features/file-access";
import { AgentPicker } from "@/desktop/shell/DesktopLayout/workflows/AgentPicker";
import { useEditor, useEditorState } from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { askBuilder, useTalks, type Said } from "./builder";

const nothing: Said[] = [];

/** Says one thing in a chat: the person's in a box, an answer as plain text. */
export function SaidLine({ said }: { said: Said }) {
  if (said.from === "person")
    return (
      <Surface tone="faint" radius="lg" className="ml-8 self-end px-3 py-2">
        <Text size="body" wrap className="whitespace-pre-wrap">
          {said.text}
        </Text>
      </Surface>
    );
  if (said.failed)
    return (
      <Text size="control" tone="danger" wrap className="whitespace-pre-wrap">
        {said.text}
      </Text>
    );
  return <PreviewMarkdown text={said.text} />;
}

/** Builds and changes the workflow by talking to an agent. */
export function ChatTab() {
  const editor = useEditor();
  const id = useEditorState((state) => state.id);
  const services = useList("services").items;
  const said = useTalks((state) => state.said[id]) ?? nothing;
  const busy = useTalks((state) => Boolean(state.busy[id]));
  const [text, setText] = useState("");
  const [agent, setAgent] = useState("");
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => end.current?.scrollIntoView({ block: "end" }), [said.length, busy]);
  const ready = Boolean(text.trim()) && !busy && Boolean(services);
  const send = () => {
    if (!ready || !services) return;
    setText("");
    void askBuilder(editor, services, agent, text.trim());
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="misty-scrollbar-rounded flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-3">
        {said.length ? (
          said.map((each, index) => <SaidLine key={index} said={each} />)
        ) : (
          <EmptyState title="Say what this workflow should do" />
        )}
        {busy ? (
          <span role="status" className="flex items-center gap-2">
            <StateMark kind="working" />
            <Text size="meta" tone="muted">
              Building
            </Text>
          </span>
        ) : null}
        <div ref={end} />
      </div>
      <div className="p-3 pt-0">
        <MessageComposer
          variant="card"
          inputProps={{
            "aria-label": "What to build",
            placeholder: "Add a step, fix a problem, ask how it works",
            value: text,
            onChange: (event) => setText(event.target.value),
            onKeyDown: (event) => {
              if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
              event.preventDefault();
              send();
            },
          }}
          end={
            <>
              <AgentPicker value={agent} onChange={setAgent} />
              <MessageComposerSend label="Send" disabled={!ready} onClick={send} />
            </>
          }
        />
      </div>
    </div>
  );
}
