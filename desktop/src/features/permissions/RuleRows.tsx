import { useEffect, useState } from "react";
import { OptionSelect, SettingsRow, Switch, Textarea } from "@misty-ui/desktop";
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
import type { PermissionDocuments } from "./usePermissionDocuments";

type Edit = (edit: (rules: PageRules) => PageRules) => void;

/** One rule: Yes, Ask first or No. */
export function ChoiceRow({
  label,
  line,
  value,
  options = choices,
  words = choiceWords,
  disabled,
  onChange,
}: {
  label: string;
  line?: string;
  value: Choice;
  options?: readonly Choice[];
  words?: Record<Choice, string>;
  disabled?: boolean;
  onChange: (choice: Choice) => void;
}) {
  return (
    <SettingsRow label={label} description={line}>
      <OptionSelect
        aria-label={label}
        value={value}
        disabled={disabled}
        options={options.map((choice) => ({ value: choice, label: words[choice] }))}
        onValueChange={(choice) => onChange(choice as Choice)}
      />
    </SettingsRow>
  );
}

/** What agents may do on a page, and what they may take out of it. */
export function PageRuleRows({ document, onEdit }: { document: PermissionDocument; onEdit: Edit }) {
  const { rules, page, can_edit: canEdit } = document;
  const words = pageWords[page];
  const limits = [...new Set([...hourLimits, rules.changes_per_hour])];
  return (
    <>
      <ChoiceRow
        label="Read"
        line={words.read}
        value={rules.read}
        disabled={!canEdit}
        onChange={(read) => onEdit((now) => ({ ...now, read }))}
      />
      {Object.entries(words.groups).map(([group, { label, line }]) => (
        <ChoiceRow
          key={group}
          label={label}
          line={line}
          value={rules.change[group] ?? "ask"}
          disabled={!canEdit}
          onChange={(choice) =>
            onEdit((now) => ({ ...now, change: { ...now.change, [group]: choice } }))
          }
        />
      ))}
      <ChoiceRow
        label="Share outside"
        line="Put something from here in another Space, or send it out of Misty."
        value={rules.share_outside}
        words={shareWords}
        disabled={!canEdit}
        onChange={(share_outside) => onEdit((now) => ({ ...now, share_outside }))}
      />
      <SettingsRow label="Most changes">
        <OptionSelect
          aria-label="Most changes"
          value={String(rules.changes_per_hour)}
          disabled={!canEdit}
          options={limits.map((limit) => ({ value: String(limit), label: hourLimitWords(limit) }))}
          onValueChange={(limit) => onEdit((now) => ({ ...now, changes_per_hour: Number(limit) }))}
        />
      </SettingsRow>
    </>
  );
}

/** Notes agents read before they work here. They are advice: nothing checks them. */
export function RuleNotes({ document, onEdit }: { document: PermissionDocument; onEdit: Edit }) {
  const saved = document.rules.notes;
  const [draft, setDraft] = useState(saved);
  useEffect(() => setDraft(saved), [saved]);
  return (
    <SettingsRow
      stacked
      label="Notes"
      description="Agents read these first, but Misty can't make them follow what you write here."
    >
      <Textarea
        aria-label="Notes"
        className="w-full"
        maxLength={longestNotes}
        placeholder="Such as: write tasks in plain words, and never touch the Release project."
        value={draft}
        disabled={!document.can_edit}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={() => {
          const notes = draft.trim();
          if (notes !== saved) onEdit((now) => ({ ...now, notes }));
        }}
      />
    </SettingsRow>
  );
}

const rememberLine: Partial<Record<DocumentPlace["kind"], string>> = {
  channel: "What people say here can become part of everyone's memory.",
  team: "Its tasks and comments can become part of everyone's memory.",
  page: "What it says can become part of everyone's memory.",
};

/** The rules of one channel, team, page or shared workspace, which can only be stricter. */
export function PlaceRuleRows({
  document,
  place,
  onEdit,
  onRemember,
}: {
  document: PermissionDocument;
  place: DocumentPlace;
  onEdit: Edit;
  onRemember: PermissionDocuments["remember"];
}) {
  const key = placeKey(place.kind, place.id);
  const own = document.rules.places[key];
  const { kind } = place;
  const row = (label: string, part: "read" | "change" | "share_outside") => (
    <ChoiceRow
      label={label}
      value={own?.[part] ?? "yes"}
      words={{ yes: "As the page", ask: "Ask first", no: "No" }}
      disabled={!document.can_edit}
      onChange={(choice) => onEdit((now) => withPlace(now, key, { [part]: choice }))}
    />
  );
  return (
    <>
      {row("Agents can read this", "read")}
      {row("Agents can change this", "change")}
      {row("Agents can share this outside", "share_outside")}
      {kind === "workspace" ? null : (
        <SettingsRow label="Agents can remember this" description={rememberLine[kind]}>
          <Switch
            aria-label="Agents can remember this"
            checked={place.remember}
            disabled={!place.can_change}
            onCheckedChange={(on) => onRemember(kind, place.id, on)}
          />
        </SettingsRow>
      )}
    </>
  );
}
