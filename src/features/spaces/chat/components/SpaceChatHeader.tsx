import { Hash, Lock } from "lucide-react";
import type { ReactNode } from "react";
import { ChannelHeader, type ActionBarItem } from "@misty/ui";

export function SpaceChatHeader(props: {
  locked: boolean;
  name: string;
  actions?: ReadonlyArray<ActionBarItem>;
  end?: ReactNode;
}) {
  return (
    <ChannelHeader
      icon={props.locked ? Lock : Hash}
      name={props.name}
      actions={props.actions}
      end={props.end}
    />
  );
}
