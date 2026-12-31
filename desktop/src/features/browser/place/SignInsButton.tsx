import { KeyRound } from "lucide-react";
import {
  IconButton,
  ListRow,
  PaneLoading,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Switch,
  Text,
} from "@misty-ui/desktop";
import { SiteMark } from "./SiteMark";
import { useSignIns } from "./signins";

function SignIns() {
  const { sites, allow } = useSignIns();
  return (
    <div className="flex flex-col gap-2">
      <Text size="control" weight="medium">
        Sign-ins agents can use
      </Text>
      {!sites ? (
        <PaneLoading inline label="Loading your sign-ins" />
      ) : sites.length ? (
        <div className="-mx-(--ui-row-inset) flex max-h-72 flex-col overflow-y-auto">
          {sites.map(({ site, allowed }) => (
            <ListRow
              key={site}
              leading={<SiteMark url={`https://${site}/`} />}
              label={site}
              trailing={
                <Switch
                  aria-label={`Agents can use your ${site} sign-in`}
                  checked={allowed}
                  onCheckedChange={(on) => allow(site, on)}
                />
              }
            />
          ))}
        </div>
      ) : (
        <Text size="control" tone="muted" wrap>
          Sign in to a site in Browser and it shows up here.
        </Text>
      )}
    </div>
  );
}

/** Which of the person's sign-ins their agents may browse with. */
export function SignInsButton() {
  return (
    <Popover>
      <PopoverTrigger asChild>
        <IconButton label="Sign-ins">
          <KeyRound />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent align="end" size="md" aria-label="Sign-ins agents can use">
        <SignIns />
      </PopoverContent>
    </Popover>
  );
}
