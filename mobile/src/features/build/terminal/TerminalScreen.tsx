import { tapped, type Held } from "@misty/core/keys/heldKeys";
import { createInputQueue } from "@misty/core/terminal/inputQueue";
import {
  connectShell,
  closeShell,
  openShell,
  shellEnded,
  shellInventory,
  type DeviceShell,
} from "@misty/agent-kit/host/deviceShell";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { serverOf } from "@misty/core/project/remoteFolder";
import {
  ActionSheet,
  ArrowKeys,
  BottomSheet,
  Button,
  ConfirmSheet,
  EditBar,
  EditBarGap,
  EmptyState,
  Icon,
  IconButton,
  KeyboardPage,
  KeyCap,
  ModifierKeys,
  Notice,
  PageHeader,
  PaneLoading,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { useIsFocused } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { ClipboardPaste, Copy, Ellipsis, Plus, SquareTerminal, X } from "lucide-react-native";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { AppState, View } from "react-native";
import { workspaceGone } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useStore } from "@/state/store";
import { useWorkspace } from "@/features/build/repository/AskedPage";
import { KeyboardButton } from "@/app/shell/KeyboardButton";
import type { Pages } from "@/app/shell/pages";
import { TerminalView, type TerminalViewHandle } from "./TerminalView";

/**
 * A shell in a workspace's folder, on the computer that holds the workspace. The phone draws what the shell
 * writes and sends what is typed. Nothing runs on the phone.
 */
export function TerminalScreen({ route, navigation }: NativeStackScreenProps<Pages, "Terminal">) {
  const { workspaceId, run } = route.params;
  // Dragging over the screen scrolls the shell. The screen's edge still goes back.
  useLayoutEffect(() => navigation.setOptions({ fullScreenGestureEnabled: false }), [navigation]);
  const visible = useIsFocused();
  const { workspace, computer } = useWorkspace(workspaceId);
  const computerId = computer?.id;
  const online = computer?.online ?? false;
  const name = computer?.name ?? "The computer";
  /** The computer or server the shells run on, once it is known. */
  const [runsOn, setRunsOn] = useState<string>();
  const [shells, setShells] = useState<DeviceShell[]>();
  const [shown, setShown] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const [menu, setMenu] = useState(false);
  const [closing, setClosing] = useState(false);
  const [opening, setOpening] = useState(false);
  const [text, setText] = useState<string>();
  const view = useRef<TerminalViewHandle>(null);
  const folder = useRef<string>(undefined);
  // It is typed once, into the shell that was opened for it.
  const [starts, setStarts] = useState<{ id: string; command: string }>();
  const waits = useRef(run);
  const refused = useRef(false);

  const check = useCallback(() => {
    if (!useStore.getState().computers.find((item) => item.id === computerId)?.online)
      throw new Error(
        `${name} is asleep or offline. The shell keeps running there while it is on.`,
      );
  }, [computerId, name]);
  const add = useCallback(async () => {
    if (!computerId || !folder.current) return;
    setOpening(true);
    setProblem(undefined);
    try {
      const shell = await openShell(computerId, folder.current, check);
      const command = waits.current;
      waits.current = undefined;
      if (command) setStarts({ id: shell.id, command });
      setShells((all = []) => [...all, shell]);
      setShown(shell.id);
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setOpening(false);
    }
  }, [check, computerId]);
  const load = useCallback(async () => {
    if (!computerId || !online) return;
    refused.current = false;
    setProblem(undefined);
    try {
      const place = await askApp(computerId, "workspace.terminal", { workspace: workspaceId });
      folder.current = place.folder;
      setRunsOn(serverOf(place.folder) ?? name);
      const inventory = await shellInventory(computerId, check);
      if (!inventory.folders.includes(place.folder))
        throw new Error(
          `${name} doesn’t open this workspace’s folder to your other devices. Open the workspace in Misty there, then try again.`,
        );
      const here = inventory.shells.filter((shell) => shell.folder === place.folder);
      setShells(here);
      setShown((id) => (here.some((shell) => shell.id === id) ? id : here[0]?.id));
      if (!here.length || waits.current) await add();
    } catch (reason) {
      refused.current = true;
      setProblem(reasonOf(reason));
    }
  }, [add, check, computerId, name, online, workspaceId]);
  useEffect(() => void load(), [load]);
  // The workspace may have been opened there meanwhile.
  useEffect(() => {
    if (visible && refused.current) void load();
  }, [visible, load]);

  const shell = shells?.find((item) => item.id === shown);
  const gone = (id: string) => {
    setShells((all) => all?.filter((item) => item.id !== id));
    setShown((now) => (now === id ? undefined : now));
  };
  const asleep =
    !online && `${name} is asleep or offline. The terminal runs on it, so it has to be awake.`;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Terminal"
        line={workspace && runsOn ? `${workspace.name} · runs on ${runsOn}` : workspace?.name}
        onBack={navigation.goBack}
        actions={
          shells ? (
            <>
              <IconButton
                label="New terminal"
                icon={Plus}
                disabled={opening || !online}
                onPress={() => void add()}
              />
              {shells.length ? (
                <IconButton label="More" icon={Ellipsis} onPress={() => setMenu(true)} />
              ) : null}
            </>
          ) : undefined
        }
      />
      {problem && shells ? <Notice tone="error" message={problem} className="mx-3 mt-3" /> : null}
      {!computer ? (
        <EmptyState title={workspaceGone} />
      ) : asleep || (!shells && problem) ? (
        <PaneLoading
          label="Opening the terminal"
          problem={asleep || problem}
          onRetry={() => void load()}
        />
      ) : shell ? (
        <ShellView
          key={shell.id}
          ref={view}
          shell={shell}
          check={check}
          onEnded={() => gone(shell.id)}
          onText={setText}
          starts={starts?.id === shell.id ? starts.command : undefined}
          onStarted={() => setStarts(undefined)}
        />
      ) : shells && !opening ? (
        <EmptyState
          title="No terminal is open here"
          mark={<Icon icon={SquareTerminal} size="leading" color="cream-muted" />}
          action={{ label: "New terminal", onPress: () => void add() }}
        />
      ) : (
        <View className="flex-1 items-center justify-center">
          <Spinner label="Opening the terminal" size="leading" />
        </View>
      )}
      <ActionSheet
        open={menu}
        onClose={() => setMenu(false)}
        label="Terminals"
        rows={[
          ...(shells ?? []).map((item, at) => ({
            label: `Terminal ${at + 1}`,
            selected: item.id === shown,
            onPress: () => setShown(item.id),
          })),
          ...(shell
            ? [
                { label: "Copy text", icon: Copy, onPress: () => view.current?.read() },
                {
                  label: "Close this terminal",
                  icon: X,
                  danger: true,
                  onPress: () => setClosing(true),
                },
              ]
            : []),
        ]}
      />
      <ConfirmSheet
        open={closing}
        onClose={() => setClosing(false)}
        title="Close this terminal?"
        body={`What is running in it on ${runsOn ?? name} stops.`}
        confirm="Close terminal"
        danger
        onConfirm={async () => {
          if (!shell) return;
          await closeShell(shell, check);
          gone(shell.id);
        }}
      />
      <TextSheet text={text} onClose={() => setText(undefined)} />
    </View>
  );
}

/** What the terminal shows as plain text, since dragging in it scrolls. */
function TextSheet({ text, onClose }: { text?: string; onClose: () => void }) {
  const [shown, setShown] = useState(text);
  if (text !== undefined && text !== shown) setShown(text);
  return (
    <BottomSheet
      full
      open={text !== undefined}
      onClose={onClose}
      title="Copy text"
      footer={
        <Button
          size="lg"
          variant="primary"
          label="Copy all"
          className="mx-3 mt-3"
          onPress={() => {
            void Clipboard.setStringAsync(shown ?? "");
            onClose();
          }}
        />
      }
    >
      <Text mono selectable size="caption" className="px-4">
        {shown?.trimEnd()}
      </Text>
    </BottomSheet>
  );
}

function ShellView({
  ref,
  shell,
  check,
  onEnded,
  onText,
  starts,
  onStarted,
}: {
  ref: RefObject<TerminalViewHandle | null>;
  shell: DeviceShell;
  check: () => void;
  onEnded: () => void;
  onText: (text: string) => void;
  /** Typed as soon as the shell can take it. */
  starts?: string;
  onStarted: () => void;
}) {
  const [state, setState] = useState<"connecting" | "ready" | "lost">("connecting");
  const [problem, setProblem] = useState<string>();
  const [size, setSize] = useState<{ cols: number; rows: number }>();
  const [held, setHeld] = useState<Held>({});
  const [attempt, setAttempt] = useState(0);
  const peer = useRef<ReturnType<typeof connectShell>>(undefined);
  const queue = useRef<ReturnType<typeof createInputQueue>>(undefined);
  const [opened, setOpened] = useState(false);
  const over = useRef(onEnded);
  useEffect(() => void (over.current = onEnded));

  useEffect(() => {
    if (!opened) return;
    let wanted = true;
    setState("connecting");
    setProblem(undefined);
    const interrupt = (reason: unknown) => {
      if (!wanted) return;
      if (reasonOf(reason) === shellEnded) return over.current();
      setProblem(reasonOf(reason));
      setState("lost");
      // A shell that ended while nobody watched can't be reached again.
      shellInventory(shell.computerId, check).then(
        ({ shells }) => wanted && !shells.some((item) => item.id === shell.id) && over.current(),
        () => undefined,
      );
    };
    const connected = connectShell(
      shell,
      check,
      (bytes, reset) => wanted && ref.current?.write(bytes, reset),
      interrupt,
    );
    peer.current = connected;
    queue.current = createInputQueue({
      write: (data) => connected.input(data),
      reopen: () => Promise.reject(new Error(shellEnded)),
      isSessionGone: () => false,
      onWriteError: interrupt,
    });
    connected.ready.then(() => wanted && setState("ready"), interrupt);
    return () => {
      wanted = false;
      connected.release();
      peer.current = undefined;
    };
  }, [attempt, check, opened, ref, shell]);
  useEffect(() => {
    if (state !== "ready" || !size) return;
    const timer = setTimeout(
      () => void peer.current?.resize(size.cols, size.rows).catch(() => undefined),
      150,
    );
    return () => clearTimeout(timer);
  }, [size, state]);
  const started = useRef(onStarted);
  useEffect(() => void (started.current = onStarted));
  useEffect(() => {
    if (state !== "ready" || !starts) return;
    void queue.current?.send(`${starts}\r`);
    started.current();
  }, [starts, state]);
  // iOS drops the connection of an app that isn't on the screen. The shell went on meanwhile.
  useEffect(() => {
    const listening = AppState.addEventListener(
      "change",
      (now) => now === "active" && state === "lost" && setAttempt((count) => count + 1),
    );
    return () => listening.remove();
  }, [state]);

  const key = (name: Parameters<TerminalViewHandle["key"]>[0]) => ref.current?.key(name);
  const hold = (next: Held) => {
    setHeld(next);
    ref.current?.hold(next);
  };
  const keys = (
    <View className="border-t-[0.5px] border-charcoal-border bg-charcoal-bg pt-1">
      <EditBar
        label="Terminal keys"
        end={<KeyboardButton onShow={(on) => ref.current?.focus(on)} />}
      >
        <KeyCap label="esc" spoken="Escape" onPress={() => key("escape")} />
        <ModifierKeys keys={["ctrl"]} held={held} onTap={(each) => hold(tapped(held, each))} />
        <KeyCap label="tab" spoken="Tab" onPress={() => key("tab")} />
        <EditBarGap />
        <ArrowKeys onPress={key} />
        <EditBarGap />
        <ModifierKeys
          keys={["alt", "shift"]}
          held={held}
          onTap={(each) => hold(tapped(held, each))}
        />
        <KeyCap label="home" spoken="Home" onPress={() => key("home")} />
        <KeyCap label="end" spoken="End" onPress={() => key("end")} />
        <KeyCap label="pgup" spoken="Page up" repeats onPress={() => key("pageUp")} />
        <KeyCap label="pgdn" spoken="Page down" repeats onPress={() => key("pageDown")} />
        <EditBarGap />
        <IconButton
          label="Paste"
          icon={ClipboardPaste}
          onPress={() =>
            void Clipboard.getStringAsync().then((words) => words && ref.current?.paste(words))
          }
        />
        {["|", "/", "~", "-", "_", "*", "$", "&"].map((each) => (
          <KeyCap
            key={each}
            label={each}
            spoken={`Type ${each}`}
            onPress={() => ref.current?.type(each)}
          />
        ))}
      </EditBar>
    </View>
  );
  return (
    <KeyboardPage foot={state === "ready" ? keys : undefined}>
      {state === "lost" ? (
        <Notice
          tone="error"
          message={problem ?? ""}
          action={{ label: "Reconnect", onPress: () => setAttempt((count) => count + 1) }}
          className="mx-3 mt-3"
        />
      ) : null}
      <View className="flex-1">
        <TerminalView
          ref={ref}
          busy={state === "connecting"}
          onOpened={() => setOpened(true)}
          onEnded={() => {
            setOpened(false);
            setHeld({});
          }}
          onInput={(data) => void queue.current?.send(data)}
          onSize={setSize}
          onHeld={setHeld}
          onText={onText}
          onProblem={(error) => {
            setProblem(error.message);
            setState("lost");
          }}
        />
      </View>
    </KeyboardPage>
  );
}
