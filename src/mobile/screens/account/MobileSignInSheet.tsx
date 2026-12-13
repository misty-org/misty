import { useEffect, useState } from "react";
import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "@misty/ui";
import { SignInForm, useSignInSheetStore } from "@/features/account";

export function MobileSignInSheet() {
  const reason = useSignInSheetStore((state) => state.reason);
  const initialEmail = useSignInSheetStore((state) => state.email);
  const close = useSignInSheetStore((state) => state.close);
  const [email, setEmail] = useState(initialEmail);
  const [error, setError] = useState("");

  useEffect(() => {
    setEmail(initialEmail);
    setError("");
  }, [initialEmail, reason]);

  return (
    <Dialog open={reason !== null} onOpenChange={(next) => (!next ? close() : undefined)}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Sign in</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <SignInForm
            email={email}
            onEmailChange={setEmail}
            error={error}
            onErrorChange={setError}
            onSuccess={close}
          />
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
