import { useState } from "react";
import { Plus } from "lucide-react";
import { SearchablePicker } from "@misty-ui/desktop";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { AccountDialog } from "./AccountDialog";

/** Which of the person's accounts of a service a block uses. */
export function AccountField({
  type,
  value,
  onChange,
  disabled,
  ...rest
}: {
  type: string;
  value: string;
  onChange(value: string): void;
  disabled?: boolean;
  id?: string;
}) {
  const accounts = useList("accounts").items ?? [];
  const service = useList("services").items?.find((each) => each.type === type);
  const [adding, setAdding] = useState(false);
  return (
    <>
      <SearchablePicker
        {...rest}
        variant="field"
        label="Account"
        placeholder="Choose an account"
        searchLabel="Search accounts"
        emptyLabel="No account yet"
        value={value}
        disabled={disabled}
        options={accounts
          .filter((account) => account.service === type)
          .map((account) => ({ value: account.id, label: account.name }))}
        onPick={onChange}
        actions={[{ label: "Connect an account", icon: Plus, onSelect: () => setAdding(true) }]}
      />
      {adding && service ? (
        <AccountDialog service={service} onDone={onChange} onClose={() => setAdding(false)} />
      ) : null}
    </>
  );
}
