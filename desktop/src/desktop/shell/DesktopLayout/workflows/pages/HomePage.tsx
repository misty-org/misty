import { useState } from "react";
import { ArrowLeft, SquarePen } from "lucide-react";
import {
  FramedBar,
  FramedPage,
  IconButton,
  ListRow,
  MessageComposer,
  MessageComposerSend,
  RowGroupSection,
  Text,
} from "@misty/ui";
import { AgentPicker } from "../AgentPicker";
import { askBuilder } from "../panel/builder";
import { RunChat } from "../RunChat";
import { chatKey, startOver } from "../run_chat";
import { newWorkflow } from "../workflow_actions";
import { editorFor } from "../workflow_editor";
import { useList } from "../workflow_lists";
import { openPlace } from "../workflow_paths";

const ideas = [
  {
    name: "Morning news",
    text: "Every weekday at 8, read the top stories on Hacker News, summarize the five most interesting ones and save them to a file.",
  },
  {
    name: "Page watcher",
    text: "Every hour, check a web page I give you and tell me on Slack when it changes. Remember the last version in a table.",
  },
  {
    name: "Question answerer",
    text: "Answer the questions I write in the chat from a knowledge base, and say so when the answer isn't in it.",
  },
  {
    name: "Inbox sorter",
    text: "Read my newest Gmail messages, sort them into urgent, later and noise, and keep the result in a table.",
  },
];

const nameFrom = (text: string) => {
  const words = text
    .trim()
    .split(/\s+/)
    .slice(0, 5)
    .join(" ")
    .replace(/[.,:;!?]+$/, "");
  return words.length > 40 ? `${words.slice(0, 40).trimEnd()}` : words || "New workflow";
};

/** Where a new workflow starts: say what should happen and an agent builds it. */
function NewChat() {
  const services = useList("services").items;
  const live = (useList("overview").items?.workflows ?? []).filter((each) => each.live);
  const [text, setText] = useState("");
  const [agent, setAgent] = useState("");
  const [busy, setBusy] = useState(false);
  const ready = Boolean(text.trim()) && !busy && Boolean(services);
  const send = async () => {
    if (!ready || !services) return;
    setBusy(true);
    const asked = text.trim();
    const name = ideas.find((idea) => idea.text === asked)?.name ?? nameFrom(asked);
    const id = await newWorkflow({ name });
    if (id) {
      const editor = editorFor(id);
      editor.setTab("chat");
      if (!editor.store.getState().workflow) await editor.reload();
      void askBuilder(editor, services, agent, asked);
    }
    setBusy(false);
  };
  return (
    <div className="misty-scrollbar-rounded flex h-full flex-col items-center overflow-y-auto px-6 py-10">
      <div className="my-auto flex w-full max-w-2xl flex-col gap-6">
        <Text as="h1" size="title" className="text-center">
          What should we get done?
        </Text>
        <MessageComposer
          variant="card"
          roomy
          inputProps={{
            "aria-label": "What to get done",
            placeholder: "Describe what should happen, and when",
            autoFocus: true,
            value: text,
            onChange: (event) => setText(event.target.value),
            onKeyDown: (event) => {
              if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
              event.preventDefault();
              void send();
            },
          }}
          end={
            <>
              <AgentPicker value={agent} onChange={setAgent} />
              <MessageComposerSend
                label="Build it"
                busy={busy}
                disabled={!ready}
                onClick={() => void send()}
              />
            </>
          }
        />
        <RowGroupSection title="Ideas">
          {ideas.map((idea) => (
            <ListRow
              key={idea.name}
              label={idea.name}
              description={idea.text}
              onOpen={() => setText(idea.text)}
            />
          ))}
        </RowGroupSection>
        {live.length ? (
          <RowGroupSection title="Talk to a live workflow">
            {live.map((each) => (
              <ListRow
                key={each.id}
                label={each.name}
                onOpen={() => openPlace({ view: "chat", id: each.id })}
              />
            ))}
          </RowGroupSection>
        ) : null}
      </div>
    </div>
  );
}

/** `id` is a live workflow to talk to. */
export function HomePage({ id }: { id: string }) {
  const workflow = useList("overview").items?.workflows.find((each) => each.id === id);
  if (!workflow) return <NewChat />;
  return (
    <FramedPage
      header={
        <FramedBar
          aria-label={workflow.name}
          start={
            <>
              <IconButton label="Back" onClick={() => openPlace({ view: "chat" })}>
                <ArrowLeft />
              </IconButton>
              <Text size="control" weight="medium">
                {workflow.name}
              </Text>
            </>
          }
        >
          <IconButton label="Start over" onClick={() => startOver(chatKey(workflow.id, true))}>
            <SquarePen />
          </IconButton>
        </FramedBar>
      }
    >
      <div className="mx-auto flex h-full w-full max-w-3xl flex-col">
        <RunChat workflow={workflow.id} live name={workflow.name} />
      </div>
    </FramedPage>
  );
}
