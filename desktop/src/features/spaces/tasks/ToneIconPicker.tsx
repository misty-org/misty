import { useState } from "react";
import {
  ChoiceTile,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Separator,
  TagDot,
  projectIconNames,
  projectIcons,
  tagToneName,
} from "@misty-ui/desktop";
import { tagToneNumbers } from "@misty-ui/shared/tasks";

/** Picks the icon of a team, a project or a view, and its color. */
export function ToneIconPicker({
  label,
  icon,
  tone,
  onPick,
  trigger,
}: {
  label: string;
  icon: string;
  tone: number;
  onPick(change: { icon?: string; tone?: number }): void;
  trigger: React.ReactElement;
}) {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent size="lg" align="start">
        <div className="grid gap-2">
          <div role="radiogroup" aria-label={`${label} color`} className="grid grid-cols-8 gap-1">
            {[0, ...tagToneNumbers].map((value) => (
              <ChoiceTile
                key={value}
                radio
                label={tagToneName(value)}
                selected={tone === value}
                onSelect={() => onPick({ tone: value })}
              >
                <TagDot color={value} label={tagToneName(value)} />
              </ChoiceTile>
            ))}
          </div>
          <Separator />
          <div role="radiogroup" aria-label={`${label} icon`} className="grid grid-cols-8 gap-1">
            {projectIconNames.map((name) => {
              const Glyph = projectIcons[name]!;
              return (
                <ChoiceTile
                  key={name}
                  radio
                  label={name}
                  selected={icon === name}
                  onSelect={() => {
                    onPick({ icon: icon === name ? "" : name });
                    setOpen(false);
                  }}
                >
                  <Glyph />
                </ChoiceTile>
              );
            })}
          </div>
        </div>
      </PopoverContent>
    </Popover>
  );
}
