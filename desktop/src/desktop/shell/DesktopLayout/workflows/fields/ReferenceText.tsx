import { useContext, useMemo, useRef, useState } from "react";
import { Input, SuggestionItem, SuggestionPopup, Textarea } from "@misty-ui/desktop";
import { ReferencesContext, type Reference } from "./references";

const most = 40;

/** What is being typed at the caret, when it could become a reference. */
function typing(
  text: string,
  caret: number,
): { from: number; word: string; secret: boolean } | null {
  const before = text.slice(0, caret);
  const secret = /\{\{\s*(\w*)$/.exec(before);
  if (secret) return { from: secret.index, word: secret[1]!, secret: true };
  const plain = /<([\w.-]*)$/.exec(before);
  return plain ? { from: plain.index, word: plain[1]!, secret: false } : null;
}

/** A text that can use what earlier blocks answered. Typing < offers it, and {{ offers the secrets. */
export function ReferenceText({
  value,
  onChange,
  lines = 1,
  code = false,
  password = false,
  ...rest
}: {
  value: string;
  onChange(value: string): void;
  lines?: number;
  code?: boolean;
  /** Hides what is typed, unless it only names a secret. */
  password?: boolean;
  placeholder?: string;
  disabled?: boolean;
  id?: string;
  "aria-label"?: string;
  "aria-describedby"?: string;
  "aria-invalid"?: boolean;
}) {
  const references = useContext(ReferencesContext);
  const field = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const [caret, setCaret] = useState<number | null>(null);
  const [active, setActive] = useState(0);
  const at = caret === null ? null : typing(value, caret);
  const shown = useMemo(() => {
    if (!at) return [];
    const word = at.word.toLowerCase();
    return references
      .filter((each) => each.text.startsWith("{{") === at.secret)
      .filter((each) => each.label.toLowerCase().includes(word))
      .slice(0, most);
  }, [at?.secret, at?.word, references]); // eslint-disable-line react-hooks/exhaustive-deps

  const pick = (reference: Reference) => {
    if (!at || caret === null) return;
    const after = value.slice(caret).replace(at.secret ? /^\w*\}{0,2}/ : /^[\w.-]*>?/, "");
    const next = value.slice(0, at.from) + reference.text + after;
    const to = at.from + reference.text.length;
    onChange(next);
    setCaret(null);
    requestAnimationFrame(() => {
      field.current?.focus();
      field.current?.setSelectionRange(to, to);
    });
  };

  const shared = {
    ...rest,
    ref: field,
    value,
    spellCheck: false,
    onChange: (event: { target: HTMLInputElement | HTMLTextAreaElement }) => {
      onChange(event.target.value);
      setCaret(event.target.selectionStart);
      setActive(0);
    },
    onBlur: () => setCaret(null),
    onKeyDown: (event: React.KeyboardEvent) => {
      if (!shown.length) return;
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const by = event.key === "ArrowDown" ? 1 : -1;
        setActive((now) => (now + by + shown.length) % shown.length);
      } else if (event.key === "Enter" || event.key === "Tab") {
        event.preventDefault();
        pick(shown[Math.min(active, shown.length - 1)]!);
      } else if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setCaret(null);
      }
    },
  };

  return (
    <div className="relative min-w-0">
      {lines > 1 ? (
        <Textarea {...shared} rows={lines} variant={code ? "code" : "default"} />
      ) : (
        <Input
          {...shared}
          type={
            password && value && !/^\s*\{\{\s*\w*\s*\}{0,2}\s*$/.test(value) ? "password" : "text"
          }
        />
      )}
      {shown.length ? (
        <SuggestionPopup aria-label="What this can use" followSelection>
          {shown.map((each, index) => (
            <SuggestionItem
              key={each.text}
              label={each.label}
              detail={each.detail}
              selected={index === active}
              onClick={() => pick(each)}
            />
          ))}
        </SuggestionPopup>
      ) : null}
    </div>
  );
}
