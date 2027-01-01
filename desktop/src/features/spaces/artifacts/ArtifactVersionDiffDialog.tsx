import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Columns2, History, Rows2 } from "lucide-react";
import * as Y from "yjs";
import {
  ActionBar,
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DiffView,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  MenuCheckItem,
  MenuTrigger,
  PaneLoading,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { noteFragment, noteFromState } from "@features/spaces/note/noteEngine";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { readNoteFile } from "@features/spaces/note/noteCodec";
import { roomOf } from "@features/spaces/rooms/roomKinds";
import type { Artifact, ArtifactVersion } from "./artifactTypes";

function extractYjsPlainText(doc: Y.Doc): string {
  const title = String(doc.getMap<unknown>("meta").get("title") ?? "").trim();
  const frag = noteFragment(doc);
  const blocks: string[] = [];
  if (title) blocks.push(`# ${title}`);
  const walk = (node: Y.XmlElement | Y.XmlFragment | Y.XmlText, out: string[]) => {
    if (node instanceof Y.XmlText) {
      const s = node.toString();
      if (s) out.push(s);
      return;
    }
    const children = node.toArray();
    for (const child of children) {
      if (child instanceof Y.XmlText) {
        const s = child.toString();
        if (s) out.push(s);
      } else if (child instanceof Y.XmlElement) {
        const inner: string[] = [];
        walk(child, inner);
        const joined = inner.join("").trim();
        if (joined) out.push(joined);
      }
    }
  };
  walk(frag, blocks);
  return blocks.join("\n");
}

async function loadVersionText(artifact: Artifact, version: number): Promise<string> {
  const blob = await artifactsAPI.content(artifact.space_id, artifact.id, version);
  const raw = await blob.text();
  if (roomOf(artifact) === "page") {
    const state = readNoteFile(raw);
    const doc = noteFromState(state);
    try {
      return extractYjsPlainText(doc);
    } finally {
      doc.destroy();
    }
  }
  return raw.replace(/\r\n/g, "\n");
}

type DiffLayout = "unified" | "split";

const layouts = [
  { value: "unified", label: "Unified", icon: Rows2 },
  { value: "split", label: "Split", icon: Columns2 },
] as const;

function VersionMenu({
  label,
  value,
  children,
}: {
  label: string;
  value: number;
  children: ReactNode;
}) {
  return (
    <div className="flex items-center gap-2">
      <Text size="meta" tone="muted">
        {label}
      </Text>
      <DropdownMenu>
        <MenuTrigger label={`${label} version`} value={`Version ${value}`} />
        <DropdownMenuContent align="start" className="max-h-64 overflow-y-auto">
          {children}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

export function ArtifactVersionDiffDialog({
  open,
  artifact,
  versions,
  initialTargetVersion,
  initialBaseVersion,
  onClose,
}: {
  open: boolean;
  artifact: Artifact;
  versions: ArtifactVersion[];
  initialTargetVersion: number;
  initialBaseVersion?: number;
  onClose(): void;
}) {
  const sorted = useMemo(() => [...versions].sort((a, b) => b.version - a.version), [versions]);
  const [targetVersion, setTargetVersion] = useState(initialTargetVersion);
  const defaultBase = useMemo(() => {
    if (initialBaseVersion) return initialBaseVersion;
    const older = sorted.find((v) => v.version < initialTargetVersion);
    return older?.version ?? sorted[sorted.length - 1]?.version ?? 1;
  }, [initialBaseVersion, initialTargetVersion, sorted]);
  const [baseVersion, setBaseVersion] = useState(defaultBase);
  const [layout, setLayout] = useState<DiffLayout>("unified");
  const [state, setState] = useState<
    | { kind: "loading" }
    | { kind: "error"; message: string }
    | { kind: "ready"; before: string; after: string }
  >({ kind: "loading" });

  useEffect(() => {
    setTargetVersion(initialTargetVersion);
    setBaseVersion(defaultBase);
  }, [defaultBase, initialTargetVersion]);

  useEffect(() => {
    if (!open) return;
    let live = true;
    setState({ kind: "loading" });
    void Promise.all([
      loadVersionText(artifact, baseVersion),
      loadVersionText(artifact, targetVersion),
    ]).then(
      ([before, after]) => {
        if (live) setState({ kind: "ready", before, after });
      },
      (cause: unknown) => {
        if (live) {
          setState({
            kind: "error",
            message:
              cause instanceof Error && cause.message
                ? cause.message
                : "Could not load versions to compare.",
          });
        }
      },
    );
    return () => {
      live = false;
    };
  }, [artifact, baseVersion, open, targetVersion]);

  const versionRows = (chosen: number, choose: (version: number) => void) =>
    sorted.map((v) => (
      <MenuCheckItem
        key={v.version}
        label={`Version ${v.version}`}
        checked={v.version === chosen}
        closeOnSelect
        onCheckedChange={() => choose(v.version)}
      />
    ));

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-4xl">
        <DialogHeader>
          <DialogTitle>Compare versions — {artifact.name}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <ActionBar
            label="Versions to compare"
            items={[
              {
                id: "base",
                icon: History,
                label: `Base version ${baseVersion}`,
                priority: 2,
                menu: versionRows(baseVersion, setBaseVersion),
                render: () => (
                  <VersionMenu label="Base" value={baseVersion}>
                    {versionRows(baseVersion, setBaseVersion)}
                  </VersionMenu>
                ),
              },
              {
                id: "target",
                icon: History,
                label: `Target version ${targetVersion}`,
                priority: 2,
                menu: versionRows(targetVersion, setTargetVersion),
                render: () => (
                  <VersionMenu label="Target" value={targetVersion}>
                    {versionRows(targetVersion, setTargetVersion)}
                  </VersionMenu>
                ),
              },
            ]}
            end={
              <ChoiceGroup label="Layout" value={layout} options={layouts} onChange={setLayout} />
            }
          />

          <Surface
            tone="page"
            edge="hairline"
            radius="md"
            className="misty-scrollbar max-h-[60vh] overflow-auto"
          >
            {state.kind === "loading" ? (
              <PaneLoading label="Comparing versions" />
            ) : state.kind === "error" ? (
              <ErrorState title="Could not compare versions" line={state.message} />
            ) : state.before === state.after ? (
              <EmptyState
                inline
                title="No text differences"
                line={`Version ${baseVersion} and Version ${targetVersion} have identical text content.`}
              />
            ) : (
              <DiffView
                input={{ path: artifact.name, before: state.before, after: state.after }}
                layout={layout}
                wrap
              />
            )}
          </Surface>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
