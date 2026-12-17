import { File, Filter, Layers, Plus, SlidersHorizontal } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  ConfigurationField,
  ConfigurationGroup,
  DocumentChromeToggle,
  DocumentColorPicker,
  DocumentMenuContent,
  DocumentRibbonTabStrip,
  DropdownMenu,
  DropdownMenuContent,
  FormFactorProvider,
  IconButton,
  Input,
  LibraryCreateShelf,
  ListRow,
  MenuItem,
  MenuTrigger,
  NavRow,
  OptionSelect,
  SearchField,
  SettingsRow,
  SettingsSection,
  TooltipProvider,
  TreeRow,
  WorkbenchSidebar,
} from "@misty/ui";

const noop = () => {};
const choices = [
  { label: "List", value: "list" },
  { label: "Board", value: "board" },
];

export function ControlCheck() {
  return (
    <TooltipProvider>
      <div className="flex">
        <div className="flex flex-col items-start gap-2 p-2">
          <div data-actions="" className="flex items-center gap-1">
            <DropdownMenu>
              <MenuTrigger icon={SlidersHorizontal} label="View" />
              <DropdownMenuContent>
                <MenuItem label="Current project" icon={File} />
              </DropdownMenuContent>
            </DropdownMenu>
            <Button icon={Plus} variant="primary">
              New task
            </Button>
            <IconButton label="Filter">
              <Filter />
            </IconButton>
          </div>
          <div className="flex w-52 flex-col gap-1" data-controls="">
            <SearchField aria-label="Search projects" />
            <Input aria-label="Name" />
            <OptionSelect aria-label="Layout" value="list" options={choices} onValueChange={noop} />
            <ChoiceGroup label="View" value="list" options={choices} onChange={noop} track="bare" />
            <NavRow onClick={noop}>
              <Layers />
              Projects
            </NavRow>
            <ListRow label="Activity" leading={File} onOpen={noop} />
            <TreeRow label="Documents" chevron onOpen={noop} />
          </div>
          <div data-workbench-check="" className="flex h-56 w-72">
            <WorkbenchSidebar
              menu={
                <IconButton label="More options">
                  <Plus />
                </IconButton>
              }
              state={{ sort: "default", collapsed: [], pinned: [] }}
              onChange={noop}
              sections={[
                {
                  id: "projects",
                  title: "Projects",
                  rows: [
                    {
                      id: "one",
                      title: "A very long project name",
                      detail: "Local",
                      icon: <File />,
                      onOpen: noop,
                    },
                  ],
                },
              ]}
            />
          </div>
          <FormFactorProvider value="touch" scope="local" platform="ios">
            <Button icon={Plus}>Touch</Button>
          </FormFactorProvider>
        </div>
        <div data-extra-check="" className="flex w-64 flex-col items-start gap-2 p-2">
          <SettingsRow label="Activity" compact />
          <SettingsRow label="Show details" compact sub />
          <LibraryCreateShelf items={[{ kind: "docs", label: "New document", onCreate: noop }]} />
          <DocumentChromeToggle mode="compact" onChange={noop} />
          <DocumentRibbonTabStrip
            active="home"
            tabs={[{ id: "home", label: "Home" }]}
            onSelect={noop}
          />
          <DropdownMenu>
            <MenuTrigger label="Document menu" />
            <DocumentMenuContent>
              <MenuItem label="New page" icon={File} />
            </DocumentMenuContent>
          </DropdownMenu>
          <DocumentColorPicker
            label="Text color"
            mode="text"
            activeValue=""
            trigger={<Button>Choose color</Button>}
            onSelect={noop}
          />
        </div>
      </div>
      <section hidden data-configuration-check="" className="px-5">
        <ConfigurationGroup>
          {["Engine", "Access"].map((label) => (
            <ConfigurationField
              key={label}
              icon={Layers}
              label={label}
              value="list"
              options={choices}
              onValueChange={noop}
            />
          ))}
          <ConfigurationField icon={Layers} label="Model" value="Default" />
        </ConfigurationGroup>
        <SettingsSection title="Project">
          <SettingsRow label="Shared repository">
            <div className="flex items-center gap-2">
              <Button variant="secondary">Change</Button>
              <Button variant="danger">Unlink</Button>
            </div>
          </SettingsRow>
          <SettingsRow label="Delete project">
            <Button variant="danger">Delete</Button>
          </SettingsRow>
        </SettingsSection>
      </section>
    </TooltipProvider>
  );
}
