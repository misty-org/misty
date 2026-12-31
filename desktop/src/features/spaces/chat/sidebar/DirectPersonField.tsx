import { Field, SearchablePicker } from "@misty-ui/desktop";
import type { SpaceMember } from "@/features/spaces/api/dto/entities";

export function DirectPersonField(props: {
  members: SpaceMember[] | undefined;
  blocked: ReadonlySet<string>;
  me?: string;
  value: string;
  error: string;
  onPick(userId: string): void;
}) {
  const people = props.members?.filter(
    (member) => member.user_id !== props.me && !props.blocked.has(member.user_id),
  );
  return (
    <Field label="Person" error={props.error}>
      <SearchablePicker
        label="Person"
        variant="field"
        value={props.value || null}
        placeholder="Pick someone"
        options={people?.map((member) => ({
          value: member.user_id,
          label: member.name,
          keywords: member.email ? [member.email] : undefined,
        }))}
        searchLabel="Search people"
        emptyLabel="No one matches"
        onPick={props.onPick}
      />
    </Field>
  );
}
