import { useState } from "react";
import { createRoot } from "react-dom/client";
import { ArrowUpDown, Filter, Info, Plus, Shield, Upload } from "lucide-react";
import {
  ChoiceGroup,
  CollectionSearch,
  CollectionViewToggle,
  FramedBar,
  IconButton,
  Separator,
  ToolbarDivider,
  TooltipProvider,
} from "@misty-ui/desktop";
import "./shell.css";

function FramedBarFixture() {
  const [show, setShow] = useState<"all" | "private" | "shared">("all");
  const [query, setQuery] = useState("");
  const [view, setView] = useState<"list" | "grid">("list");
  return (
    <TooltipProvider>
      <div className="flex min-w-0 flex-col gap-6">
        <div data-testid="crowded-bar" className="min-w-0">
          <FramedBar
            aria-label="Crowded"
            start={
              <ChoiceGroup
                label="Show"
                value={show}
                onChange={setShow}
                options={[
                  { value: "all", label: "All" },
                  { value: "private", label: "Private" },
                  { value: "shared", label: "Shared" },
                ]}
              />
            }
          >
            <CollectionSearch
              aria-label="Search crowded"
              placeholder="Search the library"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
            />
            <IconButton label="Upload">
              <Upload />
            </IconButton>
            <IconButton label="Filter">
              <Filter />
            </IconButton>
            <IconButton label="Sort">
              <ArrowUpDown />
            </IconButton>
            <ToolbarDivider />
            <CollectionViewToggle value={view} onChange={setView} />
            <ToolbarDivider />
            <IconButton label="Details">
              <Info />
            </IconButton>
            <IconButton label="Rules">
              <Shield />
            </IconButton>
            <IconButton label="New">
              <Plus />
            </IconButton>
          </FramedBar>
        </div>

        <div data-testid="library-bar" className="@container/library-bar flex min-w-0 flex-col">
          <FramedBar
            aria-label="Library"
            start={
              <ChoiceGroup
                label="Show library"
                value={show}
                onChange={setShow}
                options={[
                  { value: "all", label: "All" },
                  { value: "private", label: "Private" },
                  { value: "shared", label: "Shared" },
                ]}
              />
            }
          >
            <div className="hidden @[760px]/library-bar:flex">
              <CollectionSearch
                aria-label="Search inline"
                placeholder="Search the library"
                containerClassName="w-44 xl:w-52"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onClear={() => setQuery("")}
              />
            </div>
            <IconButton label="Upload files">
              <Upload />
            </IconButton>
            <IconButton label="Filter library">
              <Filter />
            </IconButton>
            <IconButton label="Sort library">
              <ArrowUpDown />
            </IconButton>
            <ToolbarDivider />
            <CollectionViewToggle value={view} onChange={setView} />
            <ToolbarDivider />
            <IconButton label="Hide details">
              <Info />
            </IconButton>
            <IconButton label="Agent rules">
              <Shield />
            </IconButton>
            <IconButton label="New item">
              <Plus />
            </IconButton>
          </FramedBar>
          <div className="@[760px]/library-bar:hidden">
            <Separator />
            <FramedBar
              size="tools"
              start={
                <CollectionSearch
                  aria-label="Search stacked"
                  placeholder="Search the library"
                  containerClassName="w-full flex-1"
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  onClear={() => setQuery("")}
                />
              }
            />
          </div>
        </div>
      </div>
    </TooltipProvider>
  );
}

createRoot(document.getElementById("root")!).render(<FramedBarFixture />);
