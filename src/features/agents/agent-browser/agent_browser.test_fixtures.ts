import { fireEvent, screen } from "@testing-library/react";

export function openMore() {
  fireEvent.pointerDown(screen.getByRole("button", { name: "More browser actions" }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
}

export function findRequest(operation: string, query: string) {
  return { request: { id: "page-1", scopeId: "s1", operation, query } };
}
