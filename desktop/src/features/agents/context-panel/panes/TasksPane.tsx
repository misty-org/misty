import {
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { MessageSquarePlus, Play, RotateCw, Square } from "lucide-react";
import {
  Button,
  ConfirmDeleteDialog,
  EmptyState,
  FieldError,
  FramedBar,
  IconButton,
  Input,
  RowGroupSection,
  RowGroupStack,
  SubagentPaneHeader,
  Text,
  commitScrollPosition,
  notify,
} from "@misty/ui";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import { helperEnded, type TurnHelper } from "@misty/work/turns/turn_items";
import { helperName } from "@misty/work/turns/turn_body";
import { TaskParentContext, useOpenHelper } from "@/features/agents/conversations/view/open_helper";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import {
  backgroundWorkList,
  backgroundWorkStop,
  backgroundWorkStopAll,
  listenManagedCommandEvents,
  type BackgroundStopKind,
  type BackgroundWorkSnapshot,
} from "@/native/background_work";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import { threadFoldersPort } from "@/shared/lib/thread_folders_port";
import { subagentContinuePort } from "@/shared/lib/subagent_continue_port";
import {
  CommandsMonitorsSection,
  ScheduledAndWakesSection,
  SubagentsSection,
  TaskBody,
  WorkflowsSection,
} from "./TasksPaneSections";
import { backgroundWorkErrorText, type Task } from "./tasks_pane_format";
import { useBackgroundCommands } from "./use_background_commands";
import { useChatTasks, withTrackedSubagents } from "./use_chat_tasks";

export default function TasksPane({ conversationId }: { conversationId: string }) {
  const { tasks: turnTasks, background } = useChatTasks();
  const parent = useContext(TaskParentContext);
  const scope = parent?.scope;
  const [snapshot, setSnapshot] = useState<BackgroundWorkSnapshot | null>(null);
  const [open, setOpen] = useState<Set<string>>(() => new Set());
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [stoppingAll, setStoppingAll] = useState(false);
  const [confirmStopAllOpen, setConfirmStopAllOpen] = useState(false);
  const [missingParent, setMissingParent] = useState<string | null>(null);
  const { folder: chatFolder } = useChatFolder(conversationId);
  const workingFolder =
    threadFoldersPort.maybe()?.getPrimaryFolder?.(conversationId) || chatFolder || "";
  const lastFetchRef = useRef(0);

  const refresh = useCallback(async () => {
    if (!conversationId) return;
    lastFetchRef.current = Date.now();
    try {
      const next = await backgroundWorkList(conversationId);
      setSnapshot(next);
    } catch {
      // Keep prior snapshot on transient errors.
    }
  }, [conversationId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    return watchAllRunEvents(() => {
      if (Date.now() - lastFetchRef.current < 1500) return;
      void refresh();
    });
  }, [refresh]);

  useEffect(() => {
    return listenManagedCommandEvents((ev) => {
      if (ev.conversationId !== conversationId) return;
      if (ev.kind === "exit") {
        notify({
          tone: ev.status === "failed" ? "error" : "neutral",
          message: `${ev.label} ${ev.status === "completed" ? "finished" : ev.status || "exited"}.`,
        });
      } else if (ev.kind === "output" && ev.preview) {
        notify({ message: `${ev.label}: ${ev.preview.slice(0, 120)}` });
      }
      void refresh();
    });
  }, [conversationId, refresh]);

  const {
    newCommand,
    setNewCommand,
    startingCommand,
    startCommand,
    restartCommand,
    deleteCommand,
    toggleNotify,
  } = useBackgroundCommands({
    conversationId,
    folder: workingFolder,
    refresh,
    setBusyKey,
    onStarted: (id) => setOpen((prev) => new Set([...prev, `cmd:${id}`])),
  });

  const tasks = useMemo(() => withTrackedSubagents(turnTasks, snapshot), [snapshot, turnTasks]);

  const commands = snapshot?.commands ?? [];
  const scheduledJobs = snapshot?.scheduledJobs ?? [];
  const wakes = snapshot?.wakes ?? [];
  const workflows = snapshot?.workflows ?? [];

  const runningSubagents = tasks.filter(({ helper }) => !helperEnded(helper.state));
  const runningCommands = commands.filter((cmd) => cmd.status === "running");
  const activeCount =
    runningSubagents.length +
    Math.max(runningCommands.length, background) +
    scheduledJobs.length +
    wakes.length +
    workflows.length;

  useEffect(() => {
    if (!activeCount && !snapshot?.liveSession) return;
    const interval = window.setInterval(() => {
      void refresh();
    }, 2500);
    return () => window.clearInterval(interval);
  }, [activeCount, refresh, snapshot?.liveSession]);

  const taskKey = (parentId: string, helper: TurnHelper) =>
    JSON.stringify([scope, conversationId, parentId, helper.id]);

  const focused = useOpenHelper((state) =>
    state.open?.conversationId === conversationId && state.open.frame === scope
      ? state.open
      : undefined,
  );
  const selected =
    focused &&
    tasks.find(
      ({ parentId, helper, messageId }) =>
        parentId === focused.runId &&
        messageId === focused.messageId &&
        helper.id === focused.helperId,
    );

  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (focused && scroller.current) scroller.current.scrollTop = 0;
  }, [focused]);
  const returnTo = useRef<string | null>(null);

  const back = () => {
    if (useOpenHelper.getState().open !== focused) return;
    returnTo.current = selected ? taskKey(selected.parentId, selected.helper) : null;
    useOpenHelper.getState().close();
  };

  const jump = () => {
    if (
      !selected ||
      !focused ||
      !parent ||
      parent.conversationId !== conversationId ||
      useOpenHelper.getState().open !== focused
    )
      return;
    const frame = parent.transcript.current;
    const message =
      frame &&
      Array.from(frame.querySelectorAll<HTMLElement>("[data-message-id][data-parent-run]")).find(
        (row) =>
          row.dataset.messageId === focused.messageId &&
          row.dataset.parentRun === selected.parentId,
      );
    if (!message) {
      setMissingParent(focused.helperId);
      return;
    }
    useOpenHelper.getState().close();
    useSidePanel.getState().hide();
    requestAnimationFrame(() => {
      if (
        !message.isConnected ||
        !parent.transcript.current?.contains(message) ||
        message.dataset.messageId !== focused.messageId ||
        message.dataset.parentRun !== selected.parentId
      )
        return;
      message.focus({ preventScroll: true });
      message.scrollIntoView({ block: "center" });
      commitScrollPosition(message);
    });
  };

  const toggle = (id: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const continuePort = subagentContinuePort.maybe();
  const canContinueSubagent = Boolean(conversationId && continuePort?.canContinue(conversationId));

  const handleContinueSubagent = async (task: Task) => {
    if (!continuePort || busyKey) return;
    const key = `continue:${task.helper.id}`;
    setBusyKey(key);
    try {
      const outcome = await continuePort.continueAsChat({
        sourceConversationId: conversationId,
        parentRunId: task.parentId === "background" ? undefined : task.parentId,
        helper: task.helper,
        subagentItem: task.subagentItem,
        childItems: task.childItems,
        subagentSessionId: task.childSessionId,
      });
      if (!outcome.reused) {
        notify({ message: outcome.note ?? "Opened subagent as its own chat." });
      }
    } catch (cause) {
      notify({
        tone: "error",
        message: backgroundWorkErrorText(cause, "Couldn't continue subagent as chat."),
      });
    } finally {
      setBusyKey(null);
    }
  };

  const handleStopItem = async (kind: BackgroundStopKind, id: string) => {
    const key = `stop:${kind}:${id}`;
    if (busyKey) return;
    setBusyKey(key);
    try {
      await backgroundWorkStop(conversationId, kind, id);
      await refresh();
    } catch (cause) {
      notify({
        tone: "error",
        message: backgroundWorkErrorText(cause, "Couldn't stop that background item."),
      });
    } finally {
      setBusyKey(null);
    }
  };

  const executeStopAll = async () => {
    if (stoppingAll) return;
    setStoppingAll(true);
    try {
      const result = await backgroundWorkStopAll(conversationId);
      await refresh();
      notify({
        message:
          result.totalStopped > 0
            ? `Stopped ${result.totalStopped} background ${result.totalStopped === 1 ? "item" : "items"}.`
            : "Stopped active background work.",
      });
    } catch (cause) {
      notify({
        tone: "error",
        message: backgroundWorkErrorText(cause, "Couldn't stop background work."),
      });
    } finally {
      setStoppingAll(false);
    }
  };

  const requestStopAll = () => {
    if (activeCount > 1) {
      setConfirmStopAllOpen(true);
    } else {
      void executeStopAll();
    }
  };

  const hasAnyItems =
    tasks.length > 0 ||
    commands.length > 0 ||
    background > 0 ||
    scheduledJobs.length > 0 ||
    wakes.length > 0 ||
    workflows.length > 0;

  return (
    <>
      {focused ? (
        <SubagentPaneHeader
          key={selected ? taskKey(selected.parentId, selected.helper) : "unavailable"}
          title={selected ? helperName(selected.helper) : "Task unavailable"}
          onBack={back}
          onParent={parent && selected ? jump : undefined}
        />
      ) : (
        <FramedBar
          size="tools"
          aria-label="Background work controls"
          start={
            <Text as="h2" size="control" weight="medium">
              Background work
            </Text>
          }
        >
          <IconButton label="Refresh background work" onClick={() => void refresh()}>
            <RotateCw />
          </IconButton>
          {activeCount > 0 ? (
            <Button variant="danger" size="sm" disabled={stoppingAll} onClick={requestStopAll}>
              Stop all
            </Button>
          ) : null}
        </FramedBar>
      )}

      {!focused && workingFolder ? (
        <div className="flex items-center gap-1.5 border-b border-[var(--workbench-divider)] px-3 py-2">
          <Input
            aria-label="Run a managed background command"
            value={newCommand}
            placeholder="Run a command in background (e.g. npm run dev)…"
            disabled={startingCommand}
            onChange={(e) => setNewCommand(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void startCommand();
              }
            }}
          />
          <Button
            variant="secondary"
            size="sm"
            icon={Play}
            disabled={startingCommand || !newCommand.trim()}
            onClick={() => void startCommand()}
          >
            Run
          </Button>
        </div>
      ) : null}

      {!focused && !hasAnyItems ? (
        <EmptyState title="Nothing is running in the background" />
      ) : (
        <div ref={scroller} className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto p-3">
          <RowGroupStack>
            {focused && !selected ? (
              <EmptyState
                title="This task is unavailable"
                line="Return to the original chat or choose another task."
              />
            ) : null}
            {focused && selected && missingParent === focused.helperId ? (
              <FieldError message="The parent message is no longer visible in this chat." />
            ) : null}
            {selected ? (
              <RowGroupSection
                key={taskKey(selected.parentId, selected.helper)}
                title="Task details"
              >
                <div className="flex items-center justify-end gap-1.5 px-2 pt-1.5">
                  {!helperEnded(selected.helper.state) && selected.stoppable ? (
                    <Button
                      variant="danger"
                      size="sm"
                      icon={Square}
                      disabled={busyKey !== null}
                      onClick={() => void handleStopItem("subagent", selected.helper.id)}
                    >
                      Stop
                    </Button>
                  ) : null}
                  {helperEnded(selected.helper.state) && canContinueSubagent ? (
                    <Button
                      variant="secondary"
                      size="sm"
                      icon={MessageSquarePlus}
                      disabled={busyKey !== null}
                      onClick={() => void handleContinueSubagent(selected)}
                    >
                      Continue as chat
                    </Button>
                  ) : null}
                </div>
                <TaskBody helper={selected.helper} />
              </RowGroupSection>
            ) : null}

            {!focused ? (
              <>
                <SubagentsSection
                  conversationId={conversationId}
                  scope={scope}
                  tasks={tasks}
                  open={open}
                  busyKey={busyKey}
                  canContinueSubagent={canContinueSubagent}
                  taskKey={taskKey}
                  returnTo={returnTo}
                  onToggle={toggle}
                  onStop={(kind, id) => void handleStopItem(kind, id)}
                  onContinue={(task) => void handleContinueSubagent(task)}
                />
                <CommandsMonitorsSection
                  commands={commands}
                  background={background}
                  open={open}
                  busyKey={busyKey}
                  onToggle={toggle}
                  onStop={(kind, id) => void handleStopItem(kind, id)}
                  onRestart={(item) => void restartCommand(item)}
                  onDelete={(item) => void deleteCommand(item)}
                  onToggleNotify={(item, field) => void toggleNotify(item, field)}
                />
                <ScheduledAndWakesSection
                  scheduledJobs={scheduledJobs}
                  wakes={wakes}
                  open={open}
                  busyKey={busyKey}
                  onToggle={toggle}
                  onStop={(kind, id) => void handleStopItem(kind, id)}
                />
                <WorkflowsSection
                  workflows={workflows}
                  busyKey={busyKey}
                  onStop={(kind, id) => void handleStopItem(kind, id)}
                />
              </>
            ) : null}
          </RowGroupStack>
        </div>
      )}

      <ConfirmDeleteDialog
        open={confirmStopAllOpen}
        onOpenChange={setConfirmStopAllOpen}
        title="Stop all background work?"
        what={`This stops ${activeCount} active background items for this chat.`}
        confirmLabel="Stop all"
        onConfirm={executeStopAll}
      />
    </>
  );
}
