import { Hammer } from "lucide-react";
import { Surface, Text } from "@misty-ui/desktop";

/** A message that says what someone has started on. */
export function ClaimCard({ work }: { work: string }) {
  return (
    <Surface tone="faint" radius="xl" className="mt-1 grid max-w-2xl gap-2 px-4 py-3">
      <Text bare size="meta" tone="muted" weight="medium" className="flex items-center gap-1.5">
        <Hammer aria-hidden="true" />
        Working on
      </Text>
      <Text as="p" size="body" tone="default" wrap className="m-0">
        {work}
      </Text>
    </Surface>
  );
}
