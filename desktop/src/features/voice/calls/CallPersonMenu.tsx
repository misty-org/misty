import { Hand, Maximize2, MicOff, Minimize2, MoreHorizontal, UserMinus } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  Text,
  Slider,
} from "@misty/ui";
import type { CallControls, CallPerson } from "./use_live_kit_call";

const volumeLevels = [
  { value: "1.5", label: "Volume 150%" },
  { value: "1", label: "Volume 100%" },
  { value: "0.5", label: "Volume 50%" },
  { value: "0.25", label: "Volume 25%" },
];

export function CallPersonMenu({
  person,
  controls,
  focused,
  onFocus,
  moderator,
}: {
  person: CallPerson;
  controls: CallControls;
  focused: boolean;
  onFocus: () => void;
  moderator: boolean;
}) {
  const silenced = person.volume === 0;
  return (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={MoreHorizontal} label="More" />
      <DropdownMenuContent align="end">
        <MenuItem
          icon={focused ? Minimize2 : Maximize2}
          label={focused ? "Show everyone" : "Focus"}
          onSelect={onFocus}
        />
        {person.self ? null : (
          <>
            <MenuSeparator />
            <div
              className="grid gap-1.5 px-2.5 py-1.5"
              onClick={(event) => event.stopPropagation()}
            >
              <div className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted">
                  Volume
                </Text>
                <Text size="caption" tone="bright" className="tabular-nums">
                  {`${Math.round(person.volume * 100)}%`}
                </Text>
              </div>
              <Slider
                aria-label="User volume"
                min={0}
                max={200}
                step={5}
                value={[Math.round(person.volume * 100)]}
                onValueChange={([value]) => controls.setVolume(person.id, (value ?? 0) / 100)}
              />
            </div>
            <MenuRadioGroup
              value={silenced ? "" : String(person.volume)}
              onValueChange={(value) => controls.setVolume(person.id, Number(value))}
            >
              {volumeLevels.map((level) => (
                <MenuRadioItem key={level.value} value={level.value} label={level.label} />
              ))}
            </MenuRadioGroup>
            <MenuCheckItem
              label="Mute for me"
              checked={silenced}
              onCheckedChange={(on) => controls.setVolume(person.id, on ? 0 : 1)}
            />
            {moderator ? (
              <>
                <MenuSeparator />
                {person.hand ? (
                  <MenuItem
                    icon={Hand}
                    label="Lower their hand"
                    onSelect={() => controls.lowerHandOf(person.id)}
                  />
                ) : null}
                {person.micOn ? (
                  <MenuItem
                    icon={MicOff}
                    label="Mute for everyone"
                    onSelect={() => controls.moderate(person.id, "mute")}
                  />
                ) : null}
                <MenuItem
                  icon={UserMinus}
                  label="Remove from call"
                  danger
                  onSelect={() => controls.moderate(person.id, "remove")}
                />
              </>
            ) : null}
          </>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
