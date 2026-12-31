import { ChoiceGroup } from "@misty-ui/desktop";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";

const data = [
  { value: "tables", label: "Tables" },
  { value: "files", label: "Files" },
  { value: "knowledge", label: "Knowledge bases" },
] as const;

const signIns = [
  { value: "accounts", label: "Accounts" },
  { value: "secrets", label: "Secrets" },
] as const;

/** The three kinds of data workflows keep, which are one place in the sidebar. */
export const DataTabs = ({ at }: { at: (typeof data)[number]["value"] }) => (
  <ChoiceGroup
    label="Data"
    track="bare"
    value={at}
    onChange={(view) => openPlace({ view })}
    options={data}
  />
);

/** What workflows sign in with, which is one place in the sidebar too. */
export const SignInTabs = ({ at }: { at: (typeof signIns)[number]["value"] }) => (
  <ChoiceGroup
    label="Accounts & secrets"
    track="bare"
    value={at}
    onChange={(view) => openPlace({ view })}
    options={signIns}
  />
);
