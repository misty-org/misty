import { RefreshCw } from "lucide-react";
import { useState } from "react";
import {
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  Disclosure,
  ErrorState,
  Field,
  OptionSelect,
  PaneLoading,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Text,
} from "@misty-ui/desktop";
import { pageWords, type RulePage } from "@misty/work/permissions/pageRules";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { ApprovalDecisionLog } from "./ApprovalDecisionLog";
import { AutoPolicySection } from "./AutoPolicySection";
import { PageRuleRows, PlaceRuleRows, RuleNotes } from "./RuleRows";
import { usePermissionDocuments } from "./usePermissionDocuments";

/** One document of a page: a Space's, or the owner's own when it has no Space. */
export interface RuleSide {
  id: string;
  label: string;
  page: RulePage;
  spaceId: string;
  /** The open Space when editing "Only mine" rules for a Space page, so its places load. */
  contextSpaceId?: string;
  /** Who it holds for. */
  line: string;
}

const placesTitle: Partial<Record<RulePage, string>> = {
  social: "Channels",
  tasks: "Teams",
  library: "Notebooks and pages",
  work: "Shared workspaces",
};

function SideRules({ side }: { side: RuleSide }) {
  const { documents, problem, load, change, remember } = usePermissionDocuments(
    side.spaceId,
    true,
    side.contextSpaceId,
  );
  if (problem)
    return (
      <ErrorState
        inline
        title="The rules couldn't load"
        line={problem}
        action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
      />
    );
  const document = documents?.find((item) => item.page === side.page);
  if (!document) return <PaneLoading label="Agent permissions" inline />;
  const edit = (next: Parameters<typeof change>[1]) => change(side.page, next);
  return (
    <RowGroupStack>
      <Text size="meta" tone="muted" wrap>
        {side.line}
        {document.can_edit ? "" : " Only people who manage this Space can change it."}
      </Text>
      <SettingsSection aria-label="Rules">
        <PageRuleRows document={document} onEdit={edit} />
        <RuleNotes document={document} onEdit={edit} />
      </SettingsSection>
      {document.shared || document.own || document.never ? (
        <SettingsSection title="What agents remember">
          {document.shared ? (
            <SettingsRow label="Shared memory" description={document.shared}>
              {null}
            </SettingsRow>
          ) : null}
          {document.own ? (
            <SettingsRow label="Only your memory" description={document.own}>
              {null}
            </SettingsRow>
          ) : null}
          {document.never ? (
            <SettingsRow label="Never remembered" description={document.never}>
              {null}
            </SettingsRow>
          ) : null}
        </SettingsSection>
      ) : null}
      {document.places.length ? (
        <SettingsSection
          title={placesTitle[side.page]}
          description="Each can be stricter than the page. Private ones always ask and are never remembered."
        >
          {document.places.map((place) => (
            <Disclosure key={`${place.kind}:${place.id}`} kind="row" title={place.name}>
              <PlaceRuleRows
                document={document}
                place={place}
                onEdit={edit}
                onRemember={remember}
              />
            </Disclosure>
          ))}
        </SettingsSection>
      ) : null}
      {document.text ? (
        <Disclosure kind="row" title="What agents read">
          <Text as="p" size="control" wrap className="px-2 whitespace-pre-wrap">
            {document.text}
          </Text>
        </Disclosure>
      ) : null}
    </RowGroupStack>
  );
}

const allRulePages: readonly RulePage[] = [
  "my_work",
  "work",
  "tasks",
  "social",
  "library",
  "bots",
  "calendar",
  "memory",
  "hub",
  "settings",
];

type RulesDialogTab = "page" | "auto" | "log";

/** What agents may read, change, remember and share on one page, plus Auto mode policy & decision log. */
export function PageRulesDialog({
  sides: initialSides,
  initialPage,
  initialTab = "page",
  resolveSides,
  onClose,
}: {
  sides?: RuleSide[];
  initialPage?: RulePage;
  initialTab?: RulesDialogTab;
  resolveSides?: (page: RulePage) => RuleSide[];
  onClose(): void;
}) {
  const native = hasTauriInternals();
  const [tab, setTab] = useState<RulesDialogTab>(native ? initialTab : "page");
  const [selectedPage, setSelectedPage] = useState<RulePage>(
    initialPage ?? initialSides?.[0]?.page ?? "my_work",
  );
  const sides = resolveSides ? resolveSides(selectedPage) : (initialSides ?? []);
  const [chosen, setChosen] = useState(sides[0]?.id ?? "");
  const side = sides.find((item) => item.id === chosen) ?? sides[0];
  if (!side) return null;
  const pageOptions = allRulePages.map((page) => ({
    value: page,
    label: pageWords[page].name,
  }));
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size={tab === "page" ? "md" : "lg"} layout="scroll">
        <DialogHeader>
          <DialogTitle>Agent permissions</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="grid gap-4">
            {native ? (
              <ChoiceGroup
                label="Permissions view"
                value={tab}
                options={[
                  { value: "page", label: "Page rules" },
                  { value: "auto", label: "Auto policy" },
                  { value: "log", label: "Decision log" },
                ]}
                onChange={(next) => setTab(next as RulesDialogTab)}
              />
            ) : null}
            {tab === "auto" ? (
              <AutoPolicySection includeDecisionLog={false} />
            ) : tab === "log" ? (
              <ApprovalDecisionLog compact />
            ) : (
              <>
                {resolveSides ? (
                  <Field label="Page">
                    <OptionSelect
                      aria-label="Page"
                      value={selectedPage}
                      options={pageOptions}
                      onValueChange={(next) => {
                        const page = next as RulePage;
                        setSelectedPage(page);
                        setChosen(resolveSides(page)[0]?.id ?? "");
                      }}
                    />
                  </Field>
                ) : null}
                {sides.length > 1 ? (
                  <ChoiceGroup
                    label="Whose rules"
                    value={side.id}
                    options={sides.map(({ id, label }) => ({ value: id, label }))}
                    onChange={setChosen}
                  />
                ) : null}
                <SideRules key={`${selectedPage}:${side.id}`} side={side} />
              </>
            )}
          </div>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
