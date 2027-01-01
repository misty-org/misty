import { invoke } from "./invoke";

/** One thing agents have to ask about first. */
export interface GuardRule {
  /** Its group and name, such as `work/branch-delete`. */
  id: string;
  label: string;
  on: boolean;
  /** Turned off in a nah the person set up themself, so it can't count here either. */
  offInNah: boolean;
}

export const guardRulesList = (): Promise<GuardRule[]> => invoke("guard_rules_list");

/** Turning one off first asks for Touch ID or the computer's password. */
export const guardRuleSet = (id: string, on: boolean): Promise<void> =>
  invoke("guard_rule_set", { id, on });
