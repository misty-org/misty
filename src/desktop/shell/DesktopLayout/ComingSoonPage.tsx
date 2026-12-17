import type { LucideIcon } from "lucide-react";
import { Badge, EmptyState, FramedBar, FramedPage, Text } from "@misty/ui";

export function ComingSoonPage({
  title,
  icon,
  line,
}: {
  title: string;
  icon: LucideIcon;
  line: string;
}) {
  return (
    <FramedPage
      toolbar={
        <FramedBar
          start={
            <div className="flex items-center gap-2">
              <Text as="h1" size="control" weight="semibold" tone="bright">
                {title}
              </Text>
              <Badge tone="blue">Coming soon</Badge>
            </div>
          }
        />
      }
    >
      <EmptyState title={`${title} is coming soon`} icon={icon} line={line} />
    </FramedPage>
  );
}
