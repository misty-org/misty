import type { RulePage } from "@misty/work/permissions/pageRules";
import { IconButton } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { ShieldCheck } from "lucide-react-native";
import type { PagesNavigation } from "@/shell/pages";

/** Opens what agents may do on the page it stands on. */
export function AgentRulesButton({ page }: { page: RulePage }) {
  const navigation = useNavigation<PagesNavigation>();
  return (
    <IconButton
      label="What agents can do"
      icon={ShieldCheck}
      onPress={() => navigation.navigate("AgentRules", { page })}
    />
  );
}
