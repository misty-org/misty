import { CodeBlock, Text } from "@misty-ui/desktop";

const isPlain = (value: unknown) => typeof value === "string" && !/^\s*[[{]/.test(value);

/** What went into a block or came out of it. */
export function ValueView({ label, value }: { label: string; value: unknown }) {
  if (value === undefined || value === null) return null;
  const text = typeof value === "string" ? value : JSON.stringify(value, null, 2);
  if (!text || text === "{}") return null;
  return (
    <section aria-label={label} className="flex min-w-0 flex-col gap-1.5">
      <Text size="caption" tone="muted">
        {label}
      </Text>
      <CodeBlock code={text} wrap language={isPlain(value) ? undefined : "json"} />
    </section>
  );
}
