import { Badge, Button, SectionHeading, Surface, Text } from "@misty/ui";

const EXTERNAL_CONNECTORS = [
  {
    id: "slack",
    name: "Slack",
    description: "Connect your badged Misty agents to Slack channels and threads.",
  },
  {
    id: "discord",
    name: "Discord",
    description: "Bridge server channels and DMs with owner-authorized Misty agents.",
  },
  {
    id: "telegram",
    name: "Telegram",
    description: "Run private Telegram bot sessions backed by your local Misty host.",
  },
  {
    id: "whatsapp",
    name: "WhatsApp",
    description: "Receive summaries and approvals from your Misty agents on WhatsApp.",
  },
  {
    id: "teams",
    name: "Microsoft Teams",
    description: "Bring Misty agents into Microsoft Teams channels with owner controls.",
  },
] as const;

export function ExternalConnectorsComingSoon() {
  return (
    <section className="mx-auto flex w-full max-w-5xl flex-col gap-3 px-5 pb-8">
      <div className="flex items-center justify-between gap-2">
        <SectionHeading title="External bot connectors" />
        <Badge variant="outline">Coming soon</Badge>
      </div>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {EXTERNAL_CONNECTORS.map((item) => (
          <Surface
            key={item.id}
            tone="card"
            className="flex flex-col gap-2 rounded-xl border border-[var(--border)] p-4"
          >
            <div className="flex items-center justify-between gap-2">
              <Text size="body" weight="semibold" tone="bright">
                {item.name}
              </Text>
              <Badge variant="outline">Coming soon</Badge>
            </div>
            <Text size="meta" tone="muted" wrap>
              {item.description}
            </Text>
            <div className="mt-auto pt-2">
              <Button variant="secondary" size="sm" disabled>
                Coming soon
              </Button>
            </div>
          </Surface>
        ))}
      </div>
    </section>
  );
}
