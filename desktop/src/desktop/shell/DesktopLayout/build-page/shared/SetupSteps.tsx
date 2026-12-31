import { useEffect, useState } from "react";
import {
  Button,
  CodeBlock,
  DisclosureButton,
  PaneLoading,
  StateMark,
  Text,
} from "@misty-ui/desktop";
import { writeStep } from "@misty/work/spaces/sharedWorkspaces";
import { readWorkspaceText } from "@/desktop/shell/DesktopLayout/build-page/workspaces/files/workspaceFilesHelpers";
import type { SharedWorkspaceHere } from "./sharedNative";
import type { StepOutput } from "./useJoining";

/** One file to look at before the steps run, opened in place. */
function ReviewFile({
  account,
  folder,
  path,
  changed,
}: {
  account: string;
  folder: string;
  path: string;
  changed: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState<string | null>();
  useEffect(() => {
    if (!open) return;
    let current = true;
    void readWorkspaceText({ account, root: folder }, path).then(
      (found) => current && setText(found ?? null),
      () => current && setText(null),
    );
    return () => {
      current = false;
    };
  }, [account, folder, open, path]);
  return (
    <div className="grid gap-1.5">
      <DisclosureButton open={open} onClick={() => setOpen((now) => !now)}>
        {changed ? `${path} (changed)` : path}
      </DisclosureButton>
      {!open ? null : text === undefined ? (
        <PaneLoading inline label={`Reading ${path}`} />
      ) : text === null ? (
        <Text size="meta" tone="muted" wrap>
          {`This file can’t be shown here. Look at it in ${folder} before you go on.`}
        </Text>
      ) : (
        <CodeBlock wrap code={text} className="max-h-64 overflow-y-auto" />
      )}
    </div>
  );
}

const marks = {
  running: ["working", "Running"],
  done: ["done", "Done"],
  failed: ["failed", "Failed"],
  stopped: ["failed", "Stopped"],
} as const;

function StepLine({ line, done, output }: { line: string; done: boolean; output?: StepOutput }) {
  const [mark, label] = marks[output?.state ?? (done ? "done" : "running")];
  const failed = output?.state === "failed" && output.exitCode !== null;
  return (
    <div className="grid gap-1.5">
      <div className="flex min-w-0 items-center gap-2">
        <CodeBlock wrap copy={false} language="bash" code={line} className="min-w-0 flex-1" />
        {output || done ? (
          <StateMark kind={mark} label={failed ? `Failed with code ${output.exitCode}` : label} />
        ) : null}
      </div>
      {output?.lines.length ? (
        <CodeBlock wrap code={output.lines.join("\n")} className="max-h-48 overflow-y-auto" />
      ) : null}
    </div>
  );
}

/**
 * The programs a new checkout runs and the files they read, shown in full before anything runs. Pressing Run is the
 * approval, for exactly what is shown.
 */
export function SetupSteps({
  account,
  here,
  output,
  busy,
  onRun,
  onStop,
}: {
  account: string;
  here: SharedWorkspaceHere;
  output: ReadonlyMap<number, StepOutput>;
  busy: boolean;
  onRun(fingerprint: string): void;
  onStop(): void;
}) {
  const { setup, folder } = here;
  const running = busy || setup.running;
  const nothing = !setup.steps.length && !setup.reviewFiles.length;
  if (nothing) return null;
  return (
    <div className="grid gap-3 px-3 pb-2">
      {setup.steps.map((step, index) => (
        <StepLine
          key={`${index}:${step.argv.join(" ")}`}
          line={writeStep(step)}
          done={step.done}
          output={output.get(index)}
        />
      ))}
      {setup.reviewFiles.length && folder ? (
        <div className="grid gap-1.5">
          <Text size="meta" tone="muted" wrap>
            The steps run these files, or they tell agents what to do. Look at them first.
          </Text>
          {setup.reviewFiles.map((path) => (
            <ReviewFile
              key={path}
              account={account}
              folder={folder}
              path={path}
              changed={setup.changedFiles.includes(path)}
            />
          ))}
        </div>
      ) : null}
      {running ? (
        <Button className="justify-self-start" onClick={onStop}>
          Stop
        </Button>
      ) : setup.ready ? null : (
        <Button className="justify-self-start" onClick={() => onRun(setup.fingerprint)}>
          {setup.steps.length ? "Run" : "Approve"}
        </Button>
      )}
    </div>
  );
}
