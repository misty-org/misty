import {
  ArrowRightLeft,
  Hand,
  HeadphoneOff,
  Maximize2,
  MicOff,
  Minimize2,
  MoreHorizontal,
  UserMinus,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  Text,
  Slider,
} from "@misty-ui/desktop";
import { volumeLevels } from "@misty/live/calls/callWords";
import type { CallControls, CallPerson } from "@misty/live/calls/callTypes";

export function CallPersonMenu({
  person,
  controls,
  focused,
  onFocus,
  moderator,
  canDeafen,
  canMove,
  moveChannels,
}: {
  person: CallPerson;
  controls: CallControls;
  focused: boolean;
  onFocus: () => void;
  moderator: boolean;
  canDeafen?: boolean;
  canMove?: boolean;
  moveChannels?: ReadonlyArray<{ id: string; title: string }>;
}) {
  const silenced = person.volume === 0;
  const hasModActions = moderator || Boolean(canDeafen) || Boolean(canMove && moveChannels?.length);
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
                <MenuRadioItem key={level.value} value={String(level.value)} label={level.label} />
              ))}
            </MenuRadioGroup>
            <MenuCheckItem
              label="Mute for me"
              checked={silenced}
              onCheckedChange={(on) => controls.setVolume(person.id, on ? 0 : 1)}
            />
            {hasModActions ? (
              <>
                <MenuSeparator />
                {moderator && person.hand ? (
                  <MenuItem
                    icon={Hand}
                    label="Lower their hand"
                    onSelect={() => controls.lowerHandOf(person.id)}
                  />
                ) : null}
                {moderator && person.micOn ? (
                  <MenuItem
                    icon={MicOff}
                    label="Mute for everyone"
                    onSelect={() => controls.moderate(person.id, "mute")}
                  />
                ) : null}
                {canDeafen ? (
                  <MenuItem
                    icon={HeadphoneOff}
                    label="Deafen for everyone"
                    onSelect={() => controls.moderate(person.id, "deafen")}
                  />
                ) : null}
                {canMove && moveChannels && moveChannels.length > 0 ? (
                  <MenuSubmenu icon={ArrowRightLeft} label="Move to channel">
                    {moveChannels.map((ch) => (
                      <MenuItem
                        key={ch.id}
                        label={ch.title}
                        onSelect={() => controls.moderate(person.id, "move", ch.id)}
                      />
                    ))}
                  </MenuSubmenu>
                ) : null}
                {moderator ? (
                  <MenuItem
                    icon={UserMinus}
                    label="Remove from call"
                    danger
                    onSelect={() => controls.moderate(person.id, "remove")}
                  />
                ) : null}
              </>
            ) : null}
          </>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
