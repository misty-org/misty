import { Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  Badge,
  Button,
  ComposerDock,
  EmptyState,
  IconButton,
  MessageComposer,
  MessageComposerSend,
  PaneLoading,
  StackPage,
  Surface,
  Text,
  composerScrollClass,
  notify,
  useHideTabBar,
  useStack,
} from "@misty/ui";
import {
  hostAttachTerminal,
  hostTerminalClose,
  hostTerminalInput,
  type HostStreamHandle,
  type HostTerminalInfo,
} from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";

// eslint-disable-next-line no-control-regex
const ANSI_ESCAPE = /\x1b(?:\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-Z\\-_])/g;

function decodeBase64Chunk(b64: string): string {
  try {
    const binary = atob(b64);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
    return new TextDecoder().decode(bytes).replace(ANSI_ESCAPE, "");
  } catch {
    return "";
  }
}

export function RemoteTerminalScreen({
  hostId,
  terminalId,
  title,
}: {
  hostId: string;
  terminalId: string;
  title?: string | null;
}) {
  useHideTabBar();
  const stack = useStack();
  const [output, setOutput] = useState("");
  const [connected, setConnected] = useState(false);
  const [closedCode, setClosedCode] = useState<number | null | undefined>(undefined);
  const [error, setError] = useState("");
  const [command, setCommand] = useState("");
  const [sending, setSending] = useState(false);
  const scrollerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    let active = true;
    let handle: HostStreamHandle<HostTerminalInfo> | null = null;
    setError("");
    setConnected(false);
    setClosedCode(undefined);

    void hostAttachTerminal(hostId, terminalId, {
      onData: (event) => {
        if (!active) return;
        if (event.event === "snapshot") {
          setOutput(decodeBase64Chunk(event.data));
        } else if (event.event === "output") {
          const text = decodeBase64Chunk(event.data);
          if (text) setOutput((prev) => (prev + text).slice(-64_000));
        } else if (event.event === "closed") {
          setClosedCode(event.code ?? null);
        }
      },
      onClose: () => {
        if (active) setConnected(false);
      },
    })
      .then((stream) => {
        if (!active) {
          stream.close();
          return;
        }
        handle = stream;
        setConnected(true);
      })
      .catch((reason: unknown) => {
        if (active) setError(errorText(reason));
      });

    return () => {
      active = false;
      handle?.close();
    };
  }, [hostId, terminalId]);

  useEffect(() => {
    const el = scrollerRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [output]);

  const sendInput = async (data: string) => {
    setSending(true);
    try {
      await hostTerminalInput(hostId, terminalId, data);
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSending(false);
    }
  };

  const handleSubmit = async () => {
    const line = command;
    if (!line.length || sending) return;
    setCommand("");
    await sendInput(`${line}\n`);
  };

  const closeTerminal = async () => {
    try {
      await hostTerminalClose(hostId, terminalId);
      notify({ message: "Terminal closed" });
      stack?.pop();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    }
  };

  return (
    <StackPage className="flex flex-col overflow-hidden">
      <MobilePageWrapper
        title={title || "Terminal"}
        end={
          <div className="flex items-center gap-1.5">
            {closedCode !== undefined ? (
              <Badge>Exited</Badge>
            ) : connected ? (
              <Badge>Live</Badge>
            ) : null}
            <IconButton label="Close terminal" onClick={() => void closeTerminal()}>
              <Trash2 />
            </IconButton>
          </div>
        }
      >
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
          <div
            ref={scrollerRef}
            className={`min-h-0 flex-1 overflow-y-auto px-3 pt-2 ${composerScrollClass}`}
          >
            {error ? (
              <EmptyState title="Terminal couldn't attach" line={error} />
            ) : !connected && !output ? (
              <PaneLoading label="Connecting to terminal" />
            ) : (
              <Surface tone="card" radius="xl" className="p-3">
                <Text wrap size="meta" className="m-0 whitespace-pre-wrap break-all">
                  {output || "Connected. Type a command below."}
                </Text>
              </Surface>
            )}
          </div>

          <ComposerDock aria-label="Terminal input">
            <div className="mb-1.5 flex items-center gap-1.5 px-1">
              <Button
                variant="secondary"
                size="sm"
                disabled={sending || closedCode !== undefined}
                onClick={() => void sendInput("\x03")}
              >
                Ctrl+C
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={sending || closedCode !== undefined}
                onClick={() => void sendInput("\n")}
              >
                Enter
              </Button>
            </div>
            <MessageComposer
              variant="dock"
              inputProps={{
                value: command,
                disabled: sending || closedCode !== undefined,
                placeholder: closedCode !== undefined ? "Terminal exited" : "Send command…",
                "aria-label": "Terminal command",
                onChange: (event) => setCommand(event.target.value),
                onKeyDown: (event) => {
                  if (event.key === "Enter" && !event.shiftKey) {
                    event.preventDefault();
                    void handleSubmit();
                  }
                },
              }}
              end={
                <MessageComposerSend
                  label="Run command"
                  disabled={!command.length || sending || closedCode !== undefined}
                  onClick={() => void handleSubmit()}
                />
              }
            />
          </ComposerDock>
        </div>
      </MobilePageWrapper>
    </StackPage>
  );
}
