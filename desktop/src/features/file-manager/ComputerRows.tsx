import { Laptop } from "lucide-react";
import { NavList } from "@misty/ui";
import type { FilesPlace } from "./model";
import type { GoTo } from "./new_tab_press";
import { NewTabItem, PlaceRow, RowWithMenu } from "./SidebarRows";
import type { OtherComputer } from "./use_computers";

/** The person's other computers, each with why its files can't be reached now, if they can't. */
export function ComputerRows({
  computers,
  current,
  onGo,
}: {
  computers: OtherComputer[];
  current: FilesPlace | null;
  onGo: GoTo;
}) {
  return (
    <NavList>
      {computers.map(({ id, name, away }) => {
        const place: FilesPlace = { kind: "computer", device: id, name, path: "" };
        return (
          <RowWithMenu
            key={id}
            label={`Actions for ${name}`}
            menu={() => <NewTabItem place={place} onGo={onGo} />}
          >
            <PlaceRow
              place={place}
              current={current}
              here={current?.kind === "computer" && current.device === id}
              icon={Laptop}
              label={name}
              end={away}
              onGo={onGo}
            />
          </RowWithMenu>
        );
      })}
    </NavList>
  );
}
