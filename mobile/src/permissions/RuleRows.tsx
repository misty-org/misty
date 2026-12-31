import {
  choices,
  choiceWords,
  hourLimits,
  hourLimitWords,
  longestNotes,
  pageWords,
  placeKey,
  shareWords,
  withPlace,
  type Choice,
  type DocumentPlace,
  type PageRules,
  type PermissionDocument,
} from "@misty/work/permissions/pageRules";
import {
  ActionSheet,
  BottomSheet,
  ChoiceGroup,
  Field,
  GroupRow,
  Notice,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { usePermissions } from "@/model/permissionStore";

export type Edit = (edit: (rules: PageRules) => PageRules) => void;

type Rule = {
  label: string;
  line?: string;
  value: string;
  words: Record<string, string>;
  options: readonly string[];
  onPick: (value: string) => void;
};

const choiceRule = (
  label: string,
  line: string | undefined,
  value: Choice,
  onPick: (choice: Choice) => void,
  words = choiceWords,
): Rule => ({
  label,
  line,
  value,
  words,
  options: choices,
  onPick: (choice) => onPick(choice as Choice),
});

/** What agents may do on a page, and what they may take out of it. */
export function PageRuleRows({ document, onEdit }: { document: PermissionDocument; onEdit: Edit }) {
  const { rules, page, can_edit: canEdit } = document;
  const words = pageWords[page];
  const limits = [...new Set([...hourLimits, rules.changes_per_hour])];
  const all: Rule[] = [
    choiceRule("Read", words.read, rules.read, (read) => onEdit((now) => ({ ...now, read }))),
    ...Object.entries(words.groups).map(([group, { label, line }]) =>
      choiceRule(label, line, rules.change[group] ?? "ask", (choice) =>
        onEdit((now) => ({ ...now, change: { ...now.change, [group]: choice } })),
      ),
    ),
    choiceRule(
      "Share outside",
      "Put something from here in another Space, or send it out of Misty.",
      rules.share_outside,
      (share_outside) => onEdit((now) => ({ ...now, share_outside })),
      shareWords,
    ),
    {
      label: "Most changes",
      value: String(rules.changes_per_hour),
      options: limits.map(String),
      words: Object.fromEntries(limits.map((limit) => [String(limit), hourLimitWords(limit)])),
      onPick: (limit) => onEdit((now) => ({ ...now, changes_per_hour: Number(limit) })),
    },
  ];
  const [open, setOpen] = useState(false);
  // What a sheet is about stays while the sheet leaves.
  const [at, setAt] = useState(0);
  const picked = all[at] ?? all[0]!;
  return (
    <>
      <RowGroup>
        {all.map((rule, index) => (
          <GroupRow
            key={rule.label}
            acts
            label={rule.label}
            line={rule.line}
            value={rule.words[rule.value]}
            onPress={
              canEdit
                ? () => {
                    setAt(index);
                    setOpen(true);
                  }
                : undefined
            }
          />
        ))}
      </RowGroup>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        title={picked.label}
        rows={picked.options.map((option) => ({
          label: picked.words[option] ?? option,
          selected: option === picked.value,
          onPress: () => option !== picked.value && picked.onPick(option),
        }))}
      />
    </>
  );
}

/** Notes agents read before they work here. They are advice: nothing checks them. */
export function RuleNotes({ document, onEdit }: { document: PermissionDocument; onEdit: Edit }) {
  const saved = document.rules.notes;
  const [draft, setDraft] = useState(saved);
  const [shown, setShown] = useState(saved);
  if (saved !== shown) {
    setShown(saved);
    setDraft(saved);
  }
  return (
    <View className="mx-3">
      <Field
        multiline
        label="Notes"
        hint="Agents read these first, but Misty can’t make them follow what you write here."
        placeholder="Such as: write tasks in plain words, and never touch the Release project."
        maxLength={longestNotes}
        editable={document.can_edit}
        value={draft}
        onChangeText={setDraft}
        onBlur={() => {
          const notes = draft.trim();
          if (notes !== saved) onEdit((now) => ({ ...now, notes }));
        }}
        className="min-h-24"
      />
    </View>
  );
}

const rememberLine: Partial<Record<DocumentPlace["kind"], string>> = {
  channel: "What people say here can become part of everyone’s memory.",
  team: "Its tasks and comments can become part of everyone’s memory.",
  page: "What it says can become part of everyone’s memory.",
};

const placeWords: Record<Choice, string> = { yes: "As the page", ask: "Ask first", no: "No" };
const placeParts = [
  ["read", "Agents can read this"],
  ["change", "Agents can change this"],
  ["share_outside", "Agents can share this outside"],
] as const;

/** The rules of one channel, team, page or shared workspace, which can only be stricter. */
export function PlaceRuleSheet({
  spaceId,
  document,
  place: given,
  onEdit,
  onClose,
}: {
  spaceId: string;
  document: PermissionDocument;
  place?: DocumentPlace;
  onEdit: Edit;
  onClose: () => void;
}) {
  const refused = usePermissions((state) => state.refused);
  const [last, setLast] = useState(given);
  if (given && given !== last) setLast(given);
  const place = given ?? last;
  const key = place ? placeKey(place.kind, place.id) : "";
  const own = document.rules.places[key];
  const close = () => {
    usePermissions.setState({ refused: undefined });
    onClose();
  };
  return (
    <BottomSheet open={Boolean(given)} onClose={close} title={place?.name ?? ""}>
      <View className="gap-4 pb-3">
        {refused ? <Notice tone="error" message={refused} className="mx-3" /> : null}
        {placeParts.map(([part, label]) => (
          <View key={part} className="gap-1.5 px-4">
            <Text size="meta" tone="muted" weight="medium">
              {label}
            </Text>
            {document.can_edit ? (
              <ChoiceGroup
                label={label}
                value={own?.[part] ?? "yes"}
                options={choices.map((value) => ({ value, label: placeWords[value] }))}
                onChange={(choice) => onEdit((now) => withPlace(now, key, { [part]: choice }))}
              />
            ) : (
              <Text>{placeWords[own?.[part] ?? "yes"]}</Text>
            )}
          </View>
        ))}
        {place && place.kind !== "workspace" ? (
          <RowGroup>
            <SwitchRow
              label="Agents can remember this"
              line={rememberLine[place.kind]}
              on={place.remember}
              disabled={!place.can_change}
              onChange={(on) =>
                place.kind !== "workspace" &&
                void usePermissions.getState().remember(spaceId, place.kind, place.id, on)
              }
            />
          </RowGroup>
        ) : null}
      </View>
    </BottomSheet>
  );
}
