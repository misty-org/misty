import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import JSZip from "jszip";
import type { ItemOf } from "@misty/agent-kit/turns/turnItemTypes";
import { EngineQuestionCard } from "./EngineQuestionCard";
import { forgetQuestionDrafts } from "./questionDrafts";

const pick = vi.hoisted(() => vi.fn());
const answer = vi.hoisted(() => vi.fn());
vi.mock("@shared/lib/filePick", () => ({ pickFile: pick }));
vi.mock("@api/native/invoke", () => ({ invoke: answer }));

const check = vi.fn();
const item: ItemOf<"input_request"> = {
  id: "input",
  requestId: "req",
  turnId: "turn",
  threadId: "thread",
  ordinal: 1,
  status: "waiting",
  type: "input_request",
  questions: [
    {
      id: "tests",
      question: "Tests?",
      multiple: true,
      freeText: true,
      options: [{ label: "Unit" }],
    },
    { id: "notes", question: "Notes?", multiple: false, freeText: true, options: [] },
  ],
};
const card = (next = item, runId = "a") => (
  <EngineQuestionCard runId={runId} item={next} privateFiles checkRun={check} />
);
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement;
const showAll = () => fireEvent.click(button("Show all questions"));
const renderAll = () => {
  const view = render(card());
  showAll();
  return view;
};
const attach = (question = "Notes?") => fireEvent.click(button("Attach document to " + question));
const choose = async (name: string, contents: string, question?: string) => {
  pick.mockResolvedValueOnce(new File([contents], name));
  attach(question);
  return screen.findByText(name);
};

beforeEach(() => {
  vi.resetAllMocks();
  forgetQuestionDrafts();
});
afterEach(cleanup);

it("offers attachments only for verified private questions that can take text", () => {
  const view = render(<EngineQuestionCard runId="a" item={item} />);
  const absent = () => expect(screen.queryByText("Attach document")).toBeNull();
  absent();
  view.rerender(<EngineQuestionCard runId="a" item={item} checkRun={check} />);
  absent();
  view.rerender(<EngineQuestionCard runId="a" item={item} privateFiles />);
  absent();
  view.rerender(card({ ...item, questions: [{ ...item.questions[0]!, freeText: false }] }));
  absent();
  view.rerender(
    card({ ...item, questions: item.questions.map((q) => ({ ...q, question: "Same" })) }),
  );
  absent();
  view.rerender(card({ ...item, status: "completed" }));
  absent();
  expect(pick).not.toHaveBeenCalled();
});

it("keeps files under their question and retries the identical reviewed answer after rejection", async () => {
  renderAll();
  await choose("test.md", "Smoke", "Tests?");
  fireEvent.click(screen.getByRole("checkbox", { name: /Unit/ }));
  fireEvent.change(screen.getByLabelText("Your own answer: Tests?"), { target: { value: "CI" } });
  expect(button("Answer").disabled).toBe(true);
  await choose("notes.txt", "Line 1\nLine 2");
  expect(screen.getByText("Line 1 Line 2")).toBeTruthy();
  expect(answer).not.toHaveBeenCalled();
  answer.mockRejectedValueOnce("Please retry.");
  fireEvent.click(button("Answer"));
  await screen.findByText("Please retry.");
  expect(screen.getByText("test.md")).toBeTruthy();
  fireEvent.click(button("Answer"));
  await screen.findByText("Answered");
  expect(answer).toHaveBeenCalledTimes(2);
  for (const call of answer.mock.calls) {
    expect(call).toEqual([
      "engine_answer_question",
      {
        runId: "a",
        requestId: "req",
        answers: {
          "Tests?": ["Unit", "CI", 'Attached file "test.md"\n"Smoke"'],
          "Notes?": 'Attached file "notes.txt"\n"Line 1\\nLine 2"',
        },
      },
    ]);
  }
  expect(screen.queryByText("notes.txt")).toBeNull();
});

it("retains each document through guided navigation and rechecks authority at final review", async () => {
  render(card());
  await choose("tests.md", "Checks", "Tests?");
  fireEvent.click(button("Next"));
  await choose("notes.txt", "Notes");
  fireEvent.click(button("Previous question"));
  expect(screen.getByText("tests.md")).toBeTruthy();
  expect(screen.queryByText("notes.txt")).toBeNull();
  fireEvent.click(button("Next"));
  fireEvent.click(button("Review answers"));
  expect(screen.getByText("tests.md")).toBeTruthy();
  expect(screen.getByText("notes.txt")).toBeTruthy();
  expect(answer).not.toHaveBeenCalled();
  check.mockImplementationOnce(() => {
    throw new Error("Device changed.");
  });
  fireEvent.click(button("Answer"));
  await screen.findByText("Device changed.");
  expect(answer).not.toHaveBeenCalled();
});

it("enforces the limit across the whole request, frees a slot on removal and skips without data", async () => {
  renderAll();
  for (const name of ["a.md", "b.json", "c.csv", "d.txt"]) await choose(name, "Test");
  expect(button("Attach document to Tests?").disabled).toBe(true);
  fireEvent.click(button("Remove b.json"));
  expect(button("Attach document to Tests?").disabled).toBe(false);
  fireEvent.click(button("Skip"));
  await screen.findByText("Skipped");
  expect(answer).toHaveBeenCalledExactlyOnceWith("engine_answer_question", {
    runId: "a",
    requestId: "req",
    answers: null,
  });
});

it("drops a late picker result after a request change and resets staged documents after a run change", async () => {
  const view = renderAll();
  let finish!: (file: File) => void;
  pick.mockReturnValueOnce(
    new Promise<File>((resolve) => {
      finish = resolve;
    }),
  );
  attach();
  expect(button("Skip").disabled).toBe(true);
  expect(button("Answer").disabled).toBe(true);
  const next = { ...item, requestId: "different" };
  view.rerender(card(next));
  await act(async () => finish(new File(["stale"], "stale.txt")));
  expect(screen.queryByText("stale.txt")).toBeNull();
  showAll();
  await choose("current.txt", "Review");
  view.rerender(card(next, "b"));
  expect(screen.queryByText("current.txt")).toBeNull();
  expect(answer).not.toHaveBeenCalled();
});

it("checks the private scope again after picking and before sending", async () => {
  renderAll();
  pick.mockImplementationOnce(async () => {
    check.mockImplementationOnce(() => {
      throw new Error("Space changed.");
    });
    return new File(["never preview"], "scope.txt");
  });
  attach();
  await screen.findByText("Space changed.");
  expect(screen.queryByText("scope.txt")).toBeNull();
  await choose("current.md", "Review");
  fireEvent.click(screen.getByRole("checkbox", { name: /Unit/ }));
  check.mockImplementationOnce(() => {
    throw new Error("Device changed.");
  });
  fireEvent.click(button("Answer"));
  await screen.findByText("Device changed.");
  expect(answer).not.toHaveBeenCalled();
});

it("rejects binaries, invalid UTF-8, empty files and oversized combined answers without sending", async () => {
  renderAll();
  for (const [name, file, message] of [
    ["a.pdf", "Binary", /valid text PDF/],
    ["a.exe", "Binary", /Choose a TXT/],
    ["a.txt", new Uint8Array([255]), /UTF-8/],
    ["a.csv", " \n", /readable text/],
    ["a.txt", "abc\0", /readable text/],
    ["a.md", "a".repeat(65537), /too large/],
  ] as const) {
    pick.mockResolvedValueOnce(new File([file], name));
    attach();
    await waitFor(() => expect(button("Skip").disabled).toBe(false));
    expect(screen.getByText(message)).toBeTruthy();
    expect(screen.queryByText(name)).toBeNull();
  }
  await choose("one.txt", "a".repeat(35000));
  await choose("two.txt", "b".repeat(35000), "Tests?");
  fireEvent.click(button("Answer"));
  expect(await screen.findByText(/must fit in 64 KiB/)).toBeTruthy();
  expect(answer).not.toHaveBeenCalled();
});

it("previews extracted Word text as inert text and preserves the person's accompanying answer", async () => {
  renderAll();
  const data = await new JSZip()
    .file(
      "word/document.xml",
      '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>&lt;em&gt;data&lt;/em&gt;</w:t></w:r></w:p></w:document>',
    )
    .generateAsync({ type: "arraybuffer" });
  pick.mockResolvedValueOnce(new File([data], "brief.docx"));
  attach();
  await screen.findByText("<em>data</em>");
  fireEvent.click(screen.getByRole("checkbox", { name: /Unit/ }));
  fireEvent.change(screen.getByLabelText("Your own answer: Notes?"), {
    target: { value: "See brief" },
  });
  fireEvent.click(button("Answer"));
  await screen.findByText("Answered");
  expect(answer.mock.calls[0]![1].answers["Notes?"]).toBe(
    'See brief\n\nAttached file "brief.docx"\n"<em>data</em>"',
  );
});

it("sets a displaced single answer aside locally and never sends its document with the selected option", async () => {
  const single = { ...item, questions: [{ ...item.questions[0]!, multiple: false }] };
  render(card(single));
  const input = screen.getByLabelText("Your own answer: Tests?") as HTMLInputElement;
  fireEvent.change(input, { target: { value: "My idea" } });
  await choose("mine.md", "Personal", "Tests?");
  fireEvent.keyDown(input, { key: "1", code: "Digit1", altKey: true });
  expect(input.value).toBe("");
  expect(screen.queryByText("Personal")).toBeNull();
  fireEvent.click(button("Restore answer with documents"));
  expect(input.value).toBe("My idea");
  expect(screen.getByText("Personal")).toBeTruthy();
  fireEvent.click(screen.getByRole("radio", { name: /Unit/ }));
  fireEvent.click(button("Answer"));
  await screen.findByText("Answered");
  expect(answer).toHaveBeenCalledExactlyOnceWith("engine_answer_question", {
    runId: "a",
    requestId: "req",
    answers: { "Tests?": "Unit" },
  });
});

it("picks only from the focused answer, ignoring plain digits, numpad, repeats and composition", () => {
  renderAll();
  const field = screen.getByLabelText("Your own answer: Tests?");
  const selected = () =>
    screen.getByRole("checkbox", { name: /Unit/ }).getAttribute("aria-checked");
  const chord = { key: "1", code: "Digit1", altKey: true };
  for (const change of [
    { altKey: false },
    { ctrlKey: true },
    { metaKey: true },
    { shiftKey: true },
    { code: "Numpad1" },
    { isComposing: true },
    { repeat: true },
  ])
    fireEvent.keyDown(field, { ...chord, ...change });
  fireEvent.keyDown(screen.getByLabelText("Your own answer: Notes?"), chord);
  expect(selected()).toBe("false");
  fireEvent.keyDown(field, chord);
  fireEvent.keyDown(field, { ...chord, repeat: true });
  expect(selected()).toBe("true");
  expect(answer).not.toHaveBeenCalled();
});

it("leaves printable Option shortcuts alone on Macs and supports Control plus a digit", () => {
  vi.spyOn(window.navigator, "platform", "get").mockReturnValue("MacIntel");
  renderAll();
  const field = screen.getByLabelText("Your own answer: Tests?");
  const selected = () =>
    screen.getByRole("checkbox", { name: /Unit/ }).getAttribute("aria-checked");
  fireEvent.keyDown(field, { key: "#", code: "Digit1", altKey: true });
  expect(selected()).toBe("false");
  fireEvent.keyDown(field, { key: "1", code: "Digit1", ctrlKey: true });
  expect(selected()).toBe("true");
  fireEvent.keyDown(field, { key: "¡", code: "Digit1", altKey: true });
  expect(selected()).toBe("false");
});

it("leaves the draft intact when picking is cancelled, the host rejects a read, or the same file is picked twice", async () => {
  renderAll();
  await choose("current.txt", "Keep");
  pick.mockResolvedValueOnce(undefined);
  attach();
  await waitFor(() => expect(button("Skip").disabled).toBe(false));
  expect(screen.getByText("Keep")).toBeTruthy();
  pick.mockRejectedValueOnce("That file wasn't picked here.");
  attach();
  await screen.findByText("That file wasn't picked here.");
  pick.mockResolvedValueOnce(new File(["Discard"], "current.txt"));
  attach();
  await screen.findByText(/with the same name/);
  expect(screen.getByText("Keep")).toBeTruthy();
  expect(screen.queryByText("Discard")).toBeNull();
  expect(answer).not.toHaveBeenCalled();
});

it("pastes a document directly into a private question for review without invoking the picker", async () => {
  renderAll();
  const input = screen.getByLabelText("Your own answer: Notes?");
  const file = new File(["Review the summary"], "summary.txt");
  expect(fireEvent.paste(input, { clipboardData: { files: [file], getData: () => "" } })).toBe(
    false,
  );
  await screen.findByText("summary.txt");
  expect(pick).not.toHaveBeenCalled();
  expect(answer).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("checkbox", { name: /Unit/ }));
  fireEvent.click(button("Answer"));
  await screen.findByText("Answered");
  expect(answer.mock.calls[0][1].answers["Notes?"]).toContain("Review the summary");
});

it("refuses credentials in documents before displaying or sending them", async () => {
  renderAll();
  pick.mockResolvedValueOnce(new File(["api_key = EXAMPLE"], "notes.txt"));
  attach();
  await screen.findByText(/Remove credentials from this document/);
  expect(screen.queryByText(/EXAMPLE/)).toBeNull();
  expect(answer).not.toHaveBeenCalled();
});

it("binds locally extracted PDF text to the reviewed question", async () => {
  const mock = await import("./questionPdf");
  vi.spyOn(mock, "questionPdfText").mockResolvedValueOnce("The PDF contents");
  renderAll();
  await choose("brief.pdf", "%PDF-1.7");
  await screen.findByText("The PDF contents");
  fireEvent.click(screen.getByRole("checkbox", { name: /Unit/ }));
  fireEvent.click(button("Answer"));
  await screen.findByText("Answered");
  expect(answer.mock.calls[0][1].answers["Notes?"]).toBe(
    'Attached file "brief.pdf"\n"The PDF contents"',
  );
  expect(JSON.stringify(answer.mock.calls[0])).not.toContain("%PDF");
});
