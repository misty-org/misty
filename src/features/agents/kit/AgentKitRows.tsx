import {
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuTrigger,
  SettingsRow,
} from "@misty/ui";
import {
  kitItemName,
  kitKindNames,
  kitKinds,
  useComputerKit,
  type AgentKit,
  type KitKind,
} from "./agent_kit";

function summary(kind: KitKind, ids: string[], name: (id: string) => string) {
  if (!ids.length) return "None";
  if (ids.length <= 2) return ids.map(name).join(" and ");
  return `${name(ids[0]!)} and ${ids.length - 1} more`;
}

function KitRow(props: {
  kind: KitKind;
  engine: string;
  kit: AgentKit;
  locked?: boolean;
  onChange(kit: AgentKit): void;
}) {
  const here = useComputerKit();
  const chosen = props.kit[props.kind];
  const name = (id: string) => kitItemName(props.kind, id, here);
  const offered = (here?.[props.kind] ?? []).filter(
    (item) =>
      props.kind === "mcp_servers" ||
      !props.engine ||
      !item.engines.length ||
      item.engines.includes(props.engine),
  );
  const label = (id: string) => {
    const from = here?.[props.kind].find((item) => item.id === id)?.from;
    return from ? `${name(id)}, from ${from}` : name(id);
  };
  const ids = [...new Set([...chosen, ...offered.map((item) => item.id)])];
  const toggle = (id: string, on: boolean) =>
    props.onChange({
      ...props.kit,
      [props.kind]: on ? [...chosen, id] : chosen.filter((each) => each !== id),
    });
  return (
    <SettingsRow label={kitKindNames[props.kind]}>
      <DropdownMenu>
        <MenuTrigger
          label={kitKindNames[props.kind]}
          value={summary(props.kind, chosen, name)}
          variant="secondary"
          disabled={props.locked || !ids.length}
        />
        <DropdownMenuContent align="end">
          {ids.map((id) => (
            <MenuCheckItem
              key={id}
              label={label(id)}
              checked={chosen.includes(id)}
              onCheckedChange={(on) => toggle(id, on)}
            />
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </SettingsRow>
  );
}

export function AgentKitRows(props: {
  engine: string;
  kit: AgentKit;
  locked?: boolean;
  onChange(kit: AgentKit): void;
}) {
  return (
    <>
      {kitKinds.map((kind) => (
        <KitRow key={kind} kind={kind} {...props} />
      ))}
    </>
  );
}
