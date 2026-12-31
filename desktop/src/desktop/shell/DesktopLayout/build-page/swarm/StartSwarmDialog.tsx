import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  OptionSelect,
  RowGroupStack,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import {
  addSwarmChat,
  startSwarm,
  takeSwarmApart,
  type SwarmSetup,
} from "@misty/work/build/swarms";
import { errorText } from "@/shared/lib/format";
import { useMachineChat } from "@/desktop/shell/DesktopLayout/build-page/machine/useMachine";
import { SwarmSetupFields, usualSetup } from "./SwarmSetupFields";
import { useSwarmTemplates } from "./SwarmTemplates";
import { keepFirstMessage, useSwarmStart, type SwarmStart } from "./startSwarm";
import { readSwarms } from "./useSwarms";

const close = () => useSwarmStart.setState({ start: null });

/** Starts a swarm from a chat. Mounted once in a window. */
export function StartSwarmDialog({ scope }: { scope: string }) {
  const start = useSwarmStart((state) => state.start);
  return (
    <Dialog open={start !== null} onOpenChange={(open) => (open ? undefined : close())}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>Start a swarm</DialogTitle>
          <DialogDescription>
            This chat plans the work and splits it into other chats. They work side by side, and
            what they do comes together on one branch.
          </DialogDescription>
        </DialogHeader>
        {start ? <StartFields key={start.thread.id} scope={scope} start={start} /> : null}
      </DialogContent>
    </Dialog>
  );
}

function StartFields({ scope, start }: { scope: string; start: SwarmStart }) {
  const chats = [start.thread, ...start.others];
  const [planner, setPlanner] = useState(start.thread.id);
  const thread = chats.find((chat) => chat.id === planner) ?? start.thread;
  const others = chats.filter((chat) => chat.id !== thread.id);
  const { host, checkout, refused } = useMachineChat(thread);
  const { data: templates } = useSwarmTemplates(host, true);
  const [goal, setGoal] = useState("");
  const [template, setTemplate] = useState("");
  // Only what the person chose is sent, so the rest comes from the template.
  const [chosen, setChosen] = useState<Partial<SwarmSetup>>({});
  const [limitWrong, setLimitWrong] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const from = templates?.find((item) => item.id === template);
  const setup: SwarmSetup = {
    ...(from?.setup ?? {
      ...usualSetup,
      place: thread.worktreeMode === "machine" ? "machine" : "worktree",
    }),
    ...chosen,
  };

  const begin = async () => {
    const words = goal.trim();
    if (!words || busy || limitWrong) return;
    setBusy(true);
    setError("");
    try {
      const made = await startSwarm(
        {
          conversation: thread.id,
          goal: words,
          template: template || undefined,
          ...(host ? {} : { folder: checkout }),
          ...(from ? {} : { place: setup.place }),
          ...chosen,
        },
        host,
      );
      const place = { swarm: made.swarm };
      const refusals: string[] = [];
      for (const chat of others)
        await addSwarmChat({ ...place, conversation: chat.id, title: chat.title }, host).catch(
          (cause: unknown) => refusals.push(`${chat.title}: ${errorText(cause)}`),
        );
      keepFirstMessage(thread.id, made.first_message);
      await readSwarms(host);
      close();
      start.open?.(thread);
      if (refusals.length)
        notify({ tone: "error", message: `Not in the swarm. ${refusals.join(" ")}` });
      else if (made.unsaved)
        notify({
          message: "This folder has work that isn’t committed. The swarm’s chats begin without it.",
          action: {
            label: "Take apart",
            onSelect: () =>
              void takeSwarmApart(place, host).then(
                () => void readSwarms(host),
                (cause: unknown) => notify({ tone: "error", message: errorText(cause) }),
              ),
          },
        });
    } catch (cause) {
      setError(errorText(cause));
      setBusy(false);
    }
  };

  return (
    <>
      <DialogBody>
        <RowGroupStack>
          <Field label="What should it reach?">
            <Textarea
              autoFocus
              rows={4}
              maxLength={12_000}
              value={goal}
              disabled={busy}
              placeholder="Describe the goal and how you know it is reached"
              onChange={(event) => setGoal(event.target.value)}
            />
          </Field>
          {others.length ? (
            <Field
              label="Which chat plans?"
              hint={
                others.length === 1
                  ? "The other chat joins with its branch and gets work from it."
                  : `The other ${others.length} chats join with their branches and get work from it.`
              }
            >
              <OptionSelect
                value={planner}
                disabled={busy}
                onValueChange={setPlanner}
                options={chats.map((chat) => ({ value: chat.id, label: chat.title }))}
              />
            </Field>
          ) : null}
          {templates?.length ? (
            <Field label="Begin with">
              <OptionSelect
                value={template}
                disabled={busy}
                onValueChange={(next) => {
                  setTemplate(next);
                  setChosen({});
                  setLimitWrong(false);
                }}
                options={[
                  { value: "", label: "No plan yet" },
                  ...templates.map((item) => ({ value: item.id, label: item.name })),
                ]}
              />
            </Field>
          ) : null}
          <SwarmSetupFields
            key={template}
            scope={scope}
            host={host}
            setup={setup}
            disabled={busy}
            onLimitProblem={setLimitWrong}
            onChange={(change) => setChosen((current) => ({ ...current, ...change }))}
          />
          <FieldError message={error || refused} />
        </RowGroupStack>
      </DialogBody>
      <DialogFooter>
        <Button
          variant="primary"
          disabled={busy || !goal.trim() || limitWrong || Boolean(refused)}
          onClick={() => void begin()}
        >
          Start
        </Button>
      </DialogFooter>
    </>
  );
}
