import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { WorkspaceView } from "../src/shared/ipc";
import { rootView } from "./fixtures/workspace";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.stubGlobal("matchMedia", () => ({
  matches: true,
  addEventListener: vi.fn(),
  removeEventListener: vi.fn(),
}));
const { App } = await import("../src/app/App");
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

function reply(
  args: unknown,
  view: WorkspaceView = rootView,
  notice = "Ready",
) {
  const { input } = args as { input: object };
  return {
    ...input,
    revision: "1",
    games: "1",
    studies: "0",
    notice: "Ready",
    rows: [],
    entries: [],
    next: null,
    board: { notice, view },
  };
}

test("restored board has keyboard navigation and comments remain inert", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockImplementation((_command, args) =>
    Promise.resolve(reply(args)),
  );
  render(<App />);
  const board = await screen.findByRole("region", { name: "Доска партии" });
  screen.getByText("<script>comment</script>");
  expect(document.querySelector("script")).toBeNull();
  expect(document.querySelectorAll("cg-board")).toHaveLength(1);
  board.focus();
  await user.keyboard("{ArrowRight}");
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: { revision: "1", action: "Forward" } },
  });
  await user.click(screen.getByRole("button", { name: "Перевернуть доску" }));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: { action: "Flip" } },
  });
  const count = vi.mocked(invoke).mock.calls.length;
  screen.getByLabelText(/Ход в UCI/).focus();
  await user.keyboard("{ArrowLeft}");
  expect(vi.mocked(invoke).mock.calls.length).toBe(count);
});

test("failed moves preserve acknowledged FEN and draft; conflict and illegal replies do not invent moves", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) => Promise.resolve(reply(args)))
    .mockRejectedValueOnce(new Error("bridge"))
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, rootView, "Conflict")),
    )
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, rootView, "Illegal")),
    );
  render(<App />);
  await screen.findByRole("region", { name: "Доска партии" });
  await user.type(screen.getByLabelText(/Ход в UCI/), "e2e5");
  await user.click(screen.getByRole("button", { name: "Сделать пробный ход" }));
  await screen.findByRole("alert");
  expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
  screen.getByDisplayValue("e2e5");
  expect(
    screen
      .getByRole("button", { name: "Перевернуть доску" })
      .matches(":disabled"),
  ).toBe(true);
  await user.click(screen.getByRole("button", { name: "Восстановить доску" }));
  await screen.findByText(/Доска изменилась/);
  screen.getByDisplayValue("e2e5");
  await user.click(screen.getByRole("button", { name: "Сделать пробный ход" }));
  await screen.findByText(/Нелегальный ход/);
  expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
});

test("an obsolete matched board response cannot replace a newer snapshot", async () => {
  const user = userEvent.setup();
  let oldArgs: unknown;
  let resolve: (value: unknown) => void = () => {
    throw new Error("No pending action");
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) => Promise.resolve(reply(args)))
    .mockImplementationOnce((_command, args) => {
      oldArgs = args;
      return new Promise((done) => {
        resolve = done;
      });
    })
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, { ...rootView, revision: "3", black: true })),
    );
  render(<App />);
  await screen.findByRole("region", { name: "Доска партии" });
  await user.click(screen.getByRole("button", { name: "Перевернуть доску" }));
  // A newer read can supersede an in-flight write response.
  await user.click(screen.getByRole("button", { name: "Найти" }));
  await screen.findByText(/Чёрные снизу/);
  await act(() => {
    resolve(reply(oldArgs));
    return Promise.resolve();
  });
  screen.getByText(/Чёрные снизу/);
});
