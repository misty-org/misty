import { Button, Field, ListCard, LogoRow, PaneLoading } from "@misty/ui";

export interface ChannelEngine {
  id: string;
  name: string;
  installed: boolean;
}

export function ChannelEngineField(props: {
  engines: ChannelEngine[] | null;
  value: string;
  error: string;
  onChange(engine: string): void;
  onInstall(): void;
}) {
  const { engines } = props;
  const noneInstalled = engines !== null && !engines.some((item) => item.installed);
  return (
    <Field label="Engine" error={props.error}>
      {engines === null ? (
        <PaneLoading label="Loading engines" row />
      ) : noneInstalled ? (
        <Button type="button" variant="secondary" onClick={props.onInstall}>
          Install an engine
        </Button>
      ) : (
        <ListCard role="radiogroup" aria-label="Engine">
          {engines.map((item) => (
            <li key={item.id}>
              <LogoRow
                mark={`engine:${item.id}`}
                label={item.name}
                description={item.installed ? undefined : "Install it under Settings › Agents"}
                disabled={!item.installed}
                selected={props.value === item.id}
                onSelect={() => props.onChange(item.id)}
              />
            </li>
          ))}
        </ListCard>
      )}
    </Field>
  );
}
