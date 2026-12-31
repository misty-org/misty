import { FolderGit2 } from "lucide-react";
import {
  Badge,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Text,
} from "@misty-ui/desktop";
import type { GitSubmoduleInfo } from "@/features/agents/projectRepository";

export const rootRepository = "__root__";

/** Which repository the changes are read from: the checkout itself or one of its submodules. */
export function SubmodulePicker({
  repoLabel,
  submodules,
  value,
  onChange,
}: {
  repoLabel: string;
  submodules: readonly GitSubmoduleInfo[];
  value: string;
  onChange(next: string): void;
}) {
  const selected = submodules.find((sub) => sub.path === value);
  return (
    <div className="flex items-center gap-2 border-b border-[var(--workbench-divider)] px-3 py-1.5">
      <Text bare tone="muted" className="flex shrink-0">
        <FolderGit2 className="size-(--ui-icon)" aria-hidden="true" />
      </Text>
      <Select value={value} onValueChange={onChange}>
        <SelectTrigger aria-label="Repository or submodule" className="flex-1">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value={rootRepository} label={`Root (${repoLabel})`} />
          {submodules.map((sub) => (
            <SelectItem
              key={sub.path}
              value={sub.path}
              label={sub.status !== "clean" ? `${sub.path} (${sub.status})` : sub.path}
            />
          ))}
        </SelectContent>
      </Select>
      {selected ? (
        <Badge
          tone={
            selected.status === "modified"
              ? "amber"
              : selected.status === "conflict"
                ? "red"
                : undefined
          }
        >
          {selected.status}
        </Badge>
      ) : null}
    </div>
  );
}
