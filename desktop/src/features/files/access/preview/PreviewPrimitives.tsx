import { Text } from "@misty-ui/desktop";

export function PreviewMessage(props: {
  icon: React.ReactNode;
  title: string;
  detail: string;
  action?: React.ReactNode;
}) {
  return (
    <div className="grid h-full w-full place-items-center p-8 text-center">
      <Text bare as="div" tone="muted" className="grid max-w-md justify-items-center gap-3">
        {props.icon}
        <Text size="control" weight="semibold" tone="default" wrap>
          {props.title}
        </Text>
        <Text size="meta" tone="muted" wrap>
          {props.detail}
        </Text>
        {props.action}
      </Text>
    </div>
  );
}
