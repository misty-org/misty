import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import type { AuthUser } from "@/features/account/sessions/authSession";
import type { SavedAccountSession } from "@/features/account/sessions/accountVault";

export type SetUserState = Dispatch<SetStateAction<AuthUser | null>>;
export type SetAccounts = Dispatch<SetStateAction<SavedAccountSession[]>>;

export interface AccountStateSetters {
  setUserState: SetUserState;
  setAccounts: SetAccounts;
}

export interface AccountOperation {
  accountOperationActive: MutableRefObject<boolean>;
  beginAccountOperation: () => void;
  finishAccountOperation: () => void;
}
