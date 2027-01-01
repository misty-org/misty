import { useEffect, useMemo, useState } from "react";
import { LayoutTemplate, Undo2 } from "lucide-react";
import {
  ActionBar,
  Badge,
  Button,
  CodeBlock,
  Disclosure,
  FieldError,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { APIRequestError } from "@api/client/errors";
import {
  DEFAULT_MODEL_SELECTION_GUIDE,
  mergeModelSelectionGuidesWithTeam,
  useModelSelectionGuideState,
} from "@features/agents/tools";
import { errorText } from "@shared/lib/format";
import { useTeamEnvStore, type SpaceTeamModelGuide } from "@features/spaces/team-environment";

const dateFormatter = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

export function TeamModelGuidePanel({
  spaceId,
  spaceName,
  guide,
  onReload,
}: {
  spaceId: string;
  spaceName: string;
  guide: SpaceTeamModelGuide;
  onReload: () => Promise<void>;
}) {
  const localGuideState = useModelSelectionGuideState();
  const [draft, setDraft] = useState(guide.content);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [conflict, setConflict] = useState(false);

  useEffect(() => {
    setDraft(guide.content);
    setConflict(false);
    setError("");
  }, [guide.revision, guide.content]);

  const dirty = draft.trim() !== guide.content.trim();

  const mergedPreview = useMemo(
    () =>
      mergeModelSelectionGuidesWithTeam({
        teamGuide: draft,
        globalGuide: localGuideState.globalGuide,
      }),
    [draft, localGuideState.globalGuide],
  );

  const save = async () => {
    if (!guide.can_edit || saving || !dirty) return;
    setSaving(true);
    setError("");
    setConflict(false);
    try {
      await useTeamEnvStore.getState().saveModelGuide(spaceId, {
        revision: guide.revision,
        content: draft.trim(),
      });
      notify({ message: "Space model-selection guide saved." });
    } catch (reason) {
      if (reason instanceof APIRequestError && reason.status === 409) {
        setConflict(true);
        setError("Another admin updated this guide. Reload to view the latest revision.");
      } else {
        const msg = errorText(reason);
        setError(msg);
        notify({ tone: "error", message: msg });
      }
    } finally {
      setSaving(false);
    }
  };

  const updatedDescription = guide.updated_at
    ? `Rev #${guide.revision}, saved by ${guide.updated_by_name || "Space admin"} on ${dateFormatter.format(new Date(guide.updated_at))}`
    : `${spaceName}'s agents fall back to repository and personal guides until a Space guide is saved.`;

  return (
    <RowGroupStack>
      <SettingsSection
        title="Space model-selection guide"
        description={`Shared guidance for choosing models, engines, and reasoning effort across ${spaceName}. Never include API keys or tokens.`}
      >
        <SettingsRow label="Revision" description={updatedDescription}>
          <Badge variant="secondary">
            {guide.revision > 0 ? `Rev #${guide.revision}` : "Unset"}
          </Badge>
        </SettingsRow>

        <SettingsRow
          label="Merge precedence"
          description="Repository (.misty/model-guide.md) overrides local folder guide, which overrides this Space guide, which overrides each member's personal global guide."
        >
          <Badge tone="blue">Layered</Badge>
        </SettingsRow>

        {conflict ? (
          <SettingsRow
            label="Revision conflict"
            description="Someone else saved a newer version while you were editing."
          >
            <Button size="md" variant="secondary" onClick={() => void onReload()}>
              Load latest
            </Button>
          </SettingsRow>
        ) : null}

        <SettingsRow
          stacked
          label="Selection instructions"
          description={
            guide.can_edit
              ? "Write plain-language guidance telling coordinators and agents which models or effort levels to pick for reviews, refactors, and quick lookups."
              : "Only Space admins with agent rules permission can edit this guide."
          }
        >
          <Textarea
            aria-label="Space model-selection guide"
            className="w-full"
            rows={8}
            readOnly={!guide.can_edit}
            disabled={saving}
            placeholder={DEFAULT_MODEL_SELECTION_GUIDE}
            value={draft}
            onChange={(event) => {
              setDraft(event.target.value);
              if (error) setError("");
            }}
          />
        </SettingsRow>

        {guide.can_edit ? (
          <>
            {error ? (
              <SettingsRow label="Save error">
                <FieldError message={error} />
              </SettingsRow>
            ) : null}
            <ActionBar
              label="Model guide actions"
              className="px-2 py-2"
              items={[
                {
                  id: "template",
                  icon: LayoutTemplate,
                  label: "Use starter template",
                  priority: 1,
                  disabled: saving,
                  onSelect: () => setDraft(DEFAULT_MODEL_SELECTION_GUIDE),
                },
                {
                  id: "discard",
                  icon: Undo2,
                  label: "Discard",
                  priority: 2,
                  variant: "secondary",
                  place: "end",
                  disabled: saving || !dirty,
                  onSelect: () => {
                    setDraft(guide.content);
                    setError("");
                    setConflict(false);
                  },
                },
              ]}
              end={
                <Button
                  size="md"
                  variant="primary"
                  disabled={saving || !dirty || conflict}
                  onClick={() => void save()}
                >
                  Save
                </Button>
              }
            />
          </>
        ) : !guide.content.trim() ? (
          <div className="px-2 py-1">
            <Text size="caption" tone="muted" wrap>
              No Space model-selection guide is set yet.
            </Text>
          </div>
        ) : null}

        <Disclosure kind="row" title="Preview merged guide on this computer">
          <div className="flex flex-col gap-2 px-2 pb-2">
            <Text size="caption" tone="muted" wrap>
              Shows how this Space guide combines with your personal global guide (repository and
              folder overrides apply above both when working inside a linked repo).
            </Text>
            {mergedPreview.promptBlock ? (
              <CodeBlock header="Effective guide preview" code={mergedPreview.promptBlock} wrap />
            ) : (
              <Text size="meta" tone="muted">
                Neither this Space nor your personal global guide has instructions yet.
              </Text>
            )}
          </div>
        </Disclosure>
      </SettingsSection>
    </RowGroupStack>
  );
}
