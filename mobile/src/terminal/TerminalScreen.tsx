import { createInputQueue } from "@misty/work/terminal/input_queue";
import { connectShell, closeShell, openShell, shellEnded, shellInventory, type DeviceShell } from "@misty/work/terminal/device_shell";
import { askApp } from "@misty/work/host/app_requests";
import {
  ActionSheet,
  BottomSheet,
  Button,
  ConfirmSheet,
  EditBar,
  EditBarGap,
  EmptyState,
  Icon,
  IconButton,
  KeyboardPage,
  Notice,
  PageHeader,
  PaneLoading,
  Press,
  Spinner,
  Text,
} from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, ClipboardPaste, Copy, Ellipsis, KeyboardOff, Plus, SquareTerminal, X } from "lucide-react-native";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { AppState, Keyboard, View } from "react-native";
import { reasonOf, workspaceGone } from "@/model/asked";
import { useStore } from "@/model/store";
import { useWorkspace } from "@/repository/AskedPage";
import type { Pages } from "@/shell/pages";
import { TerminalView, type TerminalViewHandle } from "./TerminalView";

/**
 * A shell in a workspace's folder, on the computer that holds the workspace. The phone draws what the shell
 * writes and sends what is typed. Nothing runs on the phone.
 */
export function TerminalScreen({ route, navigation }: NativeStackScreenProps<Pages, "Terminal">) {
  const { workspaceId } = route.params;
  const { workspace, computer } = useWorkspace(workspaceId);
  const computerId = computer?.id;
  const online = computer?.online ?? false;
  const name = computer?.name ?? "The computer";
  const [shells, setShells] = useState<DeviceShell[]>();
  const [shown, setShown] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const [menu, setMenu] = useState(false);
  const [closing, setClosing] = useState(false);
  const [opening, setOpening] = useState(false);
  const [text, setText] = useState<string>();
  const view = useRef<TerminalViewHandle>(null);
  const folder = useRef<string>(undefined);

  const check = useCallback(() => {
    if (!useStore.getState().computers.find((item) => item.id === computerId)?.online) throw new Error(`${name} is asleep or offline. The shell keeps running there while it is on.`);
  }, [computerId, name]);
  const add = useCallback(async () => {
    if (!computerId || !folder.current) return;
    setOpening(true);
    setProblem(undefined);
    try {
      const shell = await openShell(computerId, folder.current, check);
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
    setProblem(undefined);
    try {
      const place = await askApp(computerId, "workspace.terminal", { workspace: workspaceId });
      folder.current = place.folder;
      const inventory = await shellInventory(computerId, check);
      if (!inventory.folders.includes(place.folder))
        throw new Error(`${name} doesn't open terminals in this workspace for other devices. Start an agent in it there once.`);
      const here = inventory.shells.filter((shell) => shell.folder === place.folder);
      setShells(here);
      setShown((id) => (here.some((shell) => shell.id === id) ? id : here[0]?.id));
      if (!here.length) await add();
    } catch (reason) {
      setProblem(reasonOf(reason));
    }
  }, [add, check, computerId, name, online, workspaceId]);
  useEffect(() => void load(), [load]);
  // Dragging over the screen scrolls the shell. The screen's edge still goes back.
  useLayoutEffect(() => navigation.setOptions({ fullScreenGestureEnabled: false }), [navigation]);

  const shell = shells?.find((item) => item.id === shown);
  const gone = (id: string) => {
    setShells((all) => all?.filter((item) => item.id !== id));
    setShown((now) => (now === id ? undefined : now));
  };
  const asleep = !online && `${name} is asleep or offline. The terminal runs on it, so it has to be awake.`;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Terminal"
        line={workspace ? `${workspace.name} · runs on ${name}` : undefined}
        onBack={navigation.goBack}
        actions={
          shells ? (
            <>
              <IconButton label="New terminal" icon={Plus} disabled={opening || !online} onPress={() => void add()} />
              {shells.length ? <IconButton label="More" icon={Ellipsis} onPress={() => setMenu(true)} /> : null}
            </>
          ) : undefined
        }
      />
      {problem && shells ? <Notice tone="error" message={problem} className="mx-3 mt-3" /> : null}
      {!computer ? (
        <EmptyState title={workspaceGone} />
      ) : asleep || (!shells && problem) ? (
        <PaneLoading label="Opening the terminal" problem={asleep || problem} onRetry={() => void load()} />
      ) : shell ? (
        <ShellView key={shell.id} ref={view} shell={shell} check={check} onEnded={() => gone(shell.id)} onText={setText} />
      ) : shells && !opening ? (
        <EmptyState title="No terminal is open here" mark={<Icon icon={SquareTerminal} size="leading" color="cream-muted" />} action={{ label: "New terminal", onPress: () => void add() }} />
      ) : (
        <View className="flex-1 items-center justify-center"><Spinner label="Opening the terminal" size="leading" /></View>
      )}
      <ActionSheet
        open={menu}
        onClose={() => setMenu(false)}
        label="Terminals"
        rows={[
          ...(shells ?? []).map((item, at) => ({ label: `Terminal ${at + 1}`, selected: item.id === shown, onPress: () => setShown(item.id) })),
          ...(shell
            ? [
                { label: "Copy text", icon: Copy, onPress: () => view.current?.read() },
                { label: "Close this terminal", icon: X, danger: true, onPress: () => setClosing(true) },
              ]
            : []),
        ]}
      />
      <ConfirmSheet
        open={closing}
        onClose={() => setClosing(false)}
        title="Close this terminal?"
        body={`What is running in it on ${name} stops.`}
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
      <Text mono selectable size="caption" className="px-4">{shown?.trimEnd()}</Text>
    </BottomSheet>
  );
}

function ShellView({
  ref,
  shell,
  check,
  onEnded,
  onText,
}: {
  ref: RefObject<TerminalViewHandle | null>;
  shell: DeviceShell;
  check: () => void;
  onEnded: () => void;
  onText: (text: string) => void;
}) {
  const [state, setState] = useState<"connecting" | "ready" | "lost">("connecting");
  const [problem, setProblem] = useState<string>();
  const [size, setSize] = useState<{ cols: number; rows: number }>();
  const [control, setControl] = useState(false);
  const [keyboard, setKeyboard] = useState(false);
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
    };
    const connected = connectShell(shell, check, (bytes, reset) => wanted && ref.current?.write(bytes, reset), interrupt);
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
    const timer = setTimeout(() => void peer.current?.resize(size.cols, size.rows).catch(() => undefined), 150);
    return () => clearTimeout(timer);
  }, [size, state]);
  // iOS drops the connection of an app that isn't on the screen. The shell went on meanwhile.
  useEffect(() => {
    const listening = AppState.addEventListener("change", (now) => now === "active" && state === "lost" && setAttempt((count) => count + 1));
    return () => listening.remove();
  }, [state]);
  useEffect(() => {
    const shows = Keyboard.addListener("keyboardWillShow", () => setKeyboard(true));
    const hides = Keyboard.addListener("keyboardWillHide", () => setKeyboard(false));
    return () => {
      shows.remove();
      hides.remove();
    };
  }, []);

  const key = (name: Parameters<TerminalViewHandle["key"]>[0]) => ref.current?.key(name);
  const hold = (on: boolean) => {
    setControl(on);
    ref.current?.control(on);
  };
  const keys = (
    <View className="border-t-[0.5px] border-charcoal-border bg-charcoal-bg pt-1">
      <EditBar label="Terminal keys">
        <Key label="esc" spoken="Escape" onPress={() => key("escape")} />
        <Key label="ctrl" spoken="Control" held={control} onPress={() => hold(!control)} />
        <Key label="tab" spoken="Tab" onPress={() => key("tab")} />
        <EditBarGap />
        <IconButton label="Left" icon={ArrowLeft} onPress={() => key("left")} />
        <IconButton label="Up" icon={ArrowUp} onPress={() => key("up")} />
        <IconButton label="Down" icon={ArrowDown} onPress={() => key("down")} />
        <IconButton label="Right" icon={ArrowRight} onPress={() => key("right")} />
        <EditBarGap />
        <IconButton label="Paste" icon={ClipboardPaste} onPress={() => void Clipboard.getStringAsync().then((words) => words && ref.current?.paste(words))} />
        {["|", "/", "~", "-", "_", "*", "$", "&"].map((each) => <Key key={each} label={each} spoken={`Type ${each}`} onPress={() => ref.current?.type(each)} />)}
        {keyboard ? <IconButton label="Hide the keyboard" icon={KeyboardOff} onPress={() => ref.current?.focus(false)} /> : null}
      </EditBar>
    </View>
  );
  return (
    <KeyboardPage foot={state === "ready" ? keys : undefined}>
      {state === "lost" ? <Notice tone="error" message={problem ?? ""} action={{ label: "Reconnect", onPress: () => setAttempt((count) => count + 1) }} className="mx-3 mt-3" /> : null}
      <View className="flex-1">
        <TerminalView
          ref={ref}
          busy={state === "connecting"}
          onOpened={() => setOpened(true)}
          onEnded={() => setOpened(false)}
          onInput={(data) => void queue.current?.send(data)}
          onSize={setSize}
          onControlled={() => setControl(false)}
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

function Key({ label, spoken, held, onPress }: { label: string; spoken: string; held?: boolean; onPress: () => void }) {
  return (
    <Press
      accessibilityLabel={spoken}
      accessibilityState={{ selected: held }}
      hitSlop={4}
      wash="rounded-lg bg-control-active"
      className={`min-h-9 min-w-9 items-center justify-center rounded-lg px-2 ${held ? "bg-control-active" : ""}`}
      onPress={onPress}
    >
      <Text mono tone={held ? "bright" : "default"}>{label}</Text>
    </Press>
  );
}
