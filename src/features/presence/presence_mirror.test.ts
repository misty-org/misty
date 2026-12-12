import { expect, it } from "vitest";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { useStatusStore } from "./status_store";
import "./presence_mirror";

it("mirrors each person's presence into the shared presence store", () => {
  useStatusStore.setState({
    byUser: {
      ana: { user_id: "ana", status: "online" },
      ben: { user_id: "ben", status: "dnd", custom_text: "Busy" },
    },
  });
  expect(useAccountPresence.getState().byUser).toEqual({ ana: "online", ben: "dnd" });
  useStatusStore.setState({ byUser: {} });
  expect(useAccountPresence.getState().byUser).toEqual({});
});
