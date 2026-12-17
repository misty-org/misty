import { Plus } from "lucide-react";
import {
  AgentFace,
  AppLogoImage,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FormFactorProvider,
  IconButton,
  Input,
  LogoInitial,
  LogoRow,
  Mark,
  MenuItem,
  MessageComposer,
  MistyMark,
  NavRow,
  OptionSelect,
  RowTools,
  SearchField,
  StatusBarSurface,
  StatusBarUsageArea,
  TooltipProvider,
  glyphSize,
} from "@misty/ui";

const icon =
  "data:image/svg+xml," +
  encodeURIComponent(
    '<svg viewBox="0 0 5 5" xmlns="http://www.w3.org/2000/svg"><circle cx="2" cy="2" r="2"/></svg>',
  );

export function DensityCheck() {
  return (
    <TooltipProvider>
      <div className="grid gap-2 p-2">
        <div className="flex flex-wrap items-center gap-1" data-standard>
          <Button icon={Plus}>Create</Button>
          <IconButton label="Add">
            <Plus />
          </IconButton>
          <SearchField aria-label="Search" containerClassName="w-28" />
          <Input aria-label="Name" className="w-24" />
          <div className="w-24">
            <OptionSelect
              aria-label="Pick"
              value="x"
              options={[{ label: "First", value: "x" }]}
              onValueChange={() => {}}
            />
          </div>
        </div>
        <div className="flex items-center gap-2" data-marks>
          <Plus />
          <Mark of="engine:claude" />
          <LogoInitial name="T" />
          <AppLogoImage src={icon} name="Test" size="tab" />
          <MistyMark size={glyphSize.standard} />
          <AgentFace size="glyph" mark="engine:claude" />
        </div>
        <div className="flex items-center gap-2" data-plates>
          <Mark of="aws" />
          <AppLogoImage name="No artwork" render="plate-light" size="tab" />
          <AppLogoImage src={icon} name="Plated" render="plate-light" size="tab" />
          <AgentFace size="glyph" mark="aws" />
        </div>
        <LogoRow label="Engine" mark="engine:claude" />
        <NavRow onClick={() => {}}>
          <Plus />
          One
        </NavRow>
        <NavRow face onClick={() => {}}>
          <AgentFace size="sm" mark="engine:claude" />
          Two
        </NavRow>
        <RowTools>
          <IconButton label="Insert">
            <Plus />
          </IconButton>
          <Button icon={Plus}>Insert item</Button>
        </RowTools>
        <MessageComposer variant="dock" inputProps={{ "aria-label": "Message" }} />
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button>Actions</Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <MenuItem icon={Plus} label="Add to list" />
          </DropdownMenuContent>
        </DropdownMenu>
        <div data-slot="app-workspace-shell" data-shell-mode="terminal">
          <StatusBarSurface
            usage={
              <StatusBarUsageArea
                providers={[{
                  id: "codex",
                  label: "Codex",
                  icon: <Mark of="engine:codex" size={glyphSize.compact} />,
                  windows: [{ id: "weekly", label: "Weekly", usedPercent: 42 }],
                  creditsLabel: "240 credits",
                }, {
                  id: "claude",
                  label: "Claude Code",
                  icon: <Mark of="engine:claude" size={glyphSize.compact} />,
                  windows: [],
                }]}
                display="used"
                hidden={[]}
                onDisplayChange={() => {}}
                onHiddenChange={() => {}}
                onRefresh={() => {}}
              />
            }
            start={<Button icon={Plus}>Host</Button>}
            end={<IconButton label="Open shell"><Plus /></IconButton>}
          />
        </div>
        <FormFactorProvider value="touch" scope="local" platform="ios">
          <Button icon={Plus}>Touch</Button>
        </FormFactorProvider>
      </div>
    </TooltipProvider>
  );
}
