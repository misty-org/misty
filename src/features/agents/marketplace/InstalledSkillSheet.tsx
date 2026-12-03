import {
  Button,
  Mark,
  StoreSheet,
  StoreSheetSection,
  Text,
  useConfirmDelete,
  type StoreFact,
} from "@misty/ui";
import { skillsHubAPI } from "@/features/engine-config/skills";
import { SkillLogo } from "./ExploreHeld";
import { useSkillsHere } from "./explore_installs";
import { HowToUse, SkillInstructions } from "./HowToUse";

export function InstalledSkillSheet({ ids, onClose }: { ids: string[]; onClose: () => void }) {
  const skills = useSkillsHere();
  const { confirm, dialog } = useConfirmDelete();
  const rows = (skills.rows ?? []).filter((row) => ids.includes(row.id));
  const first = rows[0];
  if (!first) return null;
  const engines = [...new Set(rows.flatMap((row) => row.targets))];
  const label = (id: string) => skills.targets.find((target) => target.id === id)?.label ?? id;
  const removable = rows.filter((row) => !row.readonly);
  const remove = () =>
    void confirm({
      title: `Remove ${first.name}?`,
      what: `${first.name} leaves every engine on this computer.`,
      confirmLabel: "Remove",
      onConfirm: async () => {
        for (const row of removable) await skillsHubAPI.uninstall(row.id);
        await skills.reload();
        onClose();
      },
    });
  const facts: StoreFact[] = [
    { label: "Source", value: first.repoOwner && first.repoName ? "GitHub" : "This computer" },
    { label: "Engines", value: String(engines.length) },
  ];
  return (
    <StoreSheet
      open
      onOpenChange={(open) => !open && onClose()}
      logo={<SkillLogo skill={first} />}
      title={first.name}
      maker={first.repoOwner ?? undefined}
      facts={facts}
    >
      <Text as="p" size="body" wrap className="m-0">
        {first.description || "A skill on your engines."}
      </Text>
      <HowToUse kind="skills" name={first.name} />
      {engines.length ? (
        <StoreSheetSection title="On your engines">
          <div className="flex min-w-0 items-center gap-2">
            {engines.map((id) => (
              <Mark key={id} of={`engine:${id}`} label={label(id)} size={27} />
            ))}
          </div>
        </StoreSheetSection>
      ) : null}
      <SkillInstructions directory={first.directory} />
      {removable.length ? (
        <div>
          <Button variant="danger" onClick={remove}>
            Remove
          </Button>
        </div>
      ) : null}
      {dialog}
    </StoreSheet>
  );
}
