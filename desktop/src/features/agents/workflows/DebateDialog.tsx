import { useState } from "react";
import { Plus, Scale, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Input,
  Surface,
  Text,
  Textarea,
} from "@misty-ui/desktop";

export interface DebateParticipant {
  id: string;
  role: string;
  engineHint: string;
}

const DEFAULT_PARTICIPANTS: DebateParticipant[] = [
  { id: "p1", role: "Architect (long-term cleanliness & scalability)", engineHint: "claude" },
  { id: "p2", role: "Pragmatist (simplicity, speed & low maintenance)", engineHint: "codex" },
  { id: "p3", role: "Skeptic (security, failure modes & edge cases)", engineHint: "gemini" },
];

export function DebateDialog({
  open,
  initialQuestion = "",
  spaceId,
  onStart,
  onClose,
}: {
  open: boolean;
  initialQuestion?: string;
  spaceId?: string | null;
  onStart(prompt: string): void;
  onClose(): void;
}) {
  const [question, setQuestion] = useState(initialQuestion);
  const [rounds, setRounds] = useState(2);
  const [participants, setParticipants] = useState<DebateParticipant[]>(DEFAULT_PARTICIPANTS);
  const [saveArtifact, setSaveArtifact] = useState(true);

  const addParticipant = () => {
    if (participants.length >= 4) return;
    setParticipants((prev) => [
      ...prev,
      { id: `p_${Date.now().toString(36)}`, role: "Domain specialist", engineHint: "" },
    ]);
  };

  const launch = () => {
    const q = question.trim();
    if (!q) return;
    const panel = participants
      .map(
        (p, i) =>
          `${i + 1}. **${p.role}**${p.engineHint.trim() ? ` (preferred engine: ${p.engineHint.trim()})` : ""}`,
      )
      .join("\n");
    const prompt = [
      `Run a structured multi-agent /debate on the following question:`,
      "",
      `> ${q}`,
      "",
      "### Panelists",
      panel,
      "",
      `### Debate Format (${rounds} round${rounds === 1 ? "" : "s"})`,
      "1. Spawn one independent child agent per panelist via `agents_start` (or `orchestration_worker-start`), giving each its assigned perspective and asking for concrete codebase/technical arguments.",
      `2. Run ${rounds > 1 ? `${rounds - 1} rebuttal round${rounds - 1 === 1 ? "" : "s"}` : "an opening round"} where panelists directly critique each other's strongest claims.`,
      "3. Synthesize a clear **Verdict & Decision Report** covering: Summary of Positions, Key Disagreements, Rebuttals, Recommended Decision, and Conditions That Would Reverse It.",
      saveArtifact && spaceId
        ? `4. Save the final Verdict report as a Space Library artifact via \`notebook_create\` (spaceId="${spaceId}", docType="review").`
        : "",
    ]
      .filter(Boolean)
      .join("\n");
    onStart(prompt);
    onClose();
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>Agent Debate</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div>
            <Text as="label" size="caption" tone="muted" className="mb-1 block">
              Question or design decision
            </Text>
            <Textarea
              rows={3}
              aria-label="Debate question"
              placeholder="e.g. Should we store document nesting via parent_artifact_id or a separate tree table?"
              value={question}
              onChange={(event) => setQuestion(event.target.value)}
            />
          </div>

          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between">
              <Text size="caption" weight="medium" tone="muted">
                Panelists ({participants.length})
              </Text>
              <Button
                size="sm"
                variant="quiet"
                icon={Plus}
                disabled={participants.length >= 4}
                onClick={addParticipant}
              >
                Add panelist
              </Button>
            </div>
            {participants.map((p, index) => (
              <Surface
                key={p.id}
                tone="card"
                edge="hairline"
                radius="md"
                className="flex items-center gap-2 p-2"
              >
                <Input
                  aria-label={`Panelist ${index + 1} perspective`}
                  className="flex-1"
                  value={p.role}
                  onChange={(event) =>
                    setParticipants((prev) =>
                      prev.map((item) =>
                        item.id === p.id ? { ...item, role: event.target.value } : item,
                      ),
                    )
                  }
                />
                <Input
                  aria-label={`Panelist ${index + 1} engine`}
                  className="w-28"
                  placeholder="engine"
                  value={p.engineHint}
                  onChange={(event) =>
                    setParticipants((prev) =>
                      prev.map((item) =>
                        item.id === p.id ? { ...item, engineHint: event.target.value } : item,
                      ),
                    )
                  }
                />
                {participants.length > 2 ? (
                  <IconButton
                    size="sm"
                    label="Remove panelist"
                    onClick={() =>
                      setParticipants((prev) => prev.filter((item) => item.id !== p.id))
                    }
                  >
                    <Trash2 />
                  </IconButton>
                ) : null}
              </Surface>
            ))}
          </div>

          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Text size="meta" tone="muted">
                Debate rounds:
              </Text>
              {([1, 2, 3] as const).map((n) => (
                <Button
                  key={n}
                  size="sm"
                  variant={rounds === n ? "secondary" : "quiet"}
                  onClick={() => setRounds(n)}
                >
                  {n}
                </Button>
              ))}
            </div>
            {spaceId ? (
              <Button
                size="sm"
                variant={saveArtifact ? "secondary" : "quiet"}
                onClick={() => setSaveArtifact((prev) => !prev)}
              >
                {saveArtifact ? "Save verdict artifact: On" : "Save verdict artifact: Off"}
              </Button>
            ) : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button icon={Scale} disabled={!question.trim()} onClick={launch}>
            Start debate
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
