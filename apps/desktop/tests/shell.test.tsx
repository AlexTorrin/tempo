import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";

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

function emptyLibrary() {
  vi.mocked(invoke).mockImplementationOnce((_command, args) => {
    const { input } = args as { input: object };
    return Promise.resolve({
      ...input,
      games: "0",
      studies: "0",
      notice: "Ready",
      rows: [],
    });
  });
}

test("the library starts empty and Settings uses the desktop response", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockResolvedValue({ version: "3.2.1", platform: "linux" });
  emptyLibrary();
  render(<App />);
  await screen.findByText("Пока нет партий");
  expect(vi.mocked(invoke).mock.calls[0]).toMatchObject([
    "local_library",
    { input: { source: null } },
  ]);
  await user.click(screen.getByRole("button", { name: "Настройки" }));
  expect(invoke).toHaveBeenCalledWith("get_app_info");
  await screen.findByText("3.2.1");
  screen.getByText("linux");
});

test("a rejected request can be retried from the keyboard", async () => {
  const user = userEvent.setup();
  emptyLibrary();
  vi.mocked(invoke)
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ version: "1.2.3", platform: "linux" });
  render(<App />);
  await user.click(screen.getByRole("button", { name: "Настройки" }));
  expect((await screen.findByRole("alert")).textContent).toMatch(/Не удалось/);
  screen.getByRole("button", { name: "Повторить" }).focus();
  await user.keyboard("{Enter}");
  await screen.findByText("1.2.3");
  expect(screen.queryByRole("alert")).toBeNull();
  expect(invoke).toHaveBeenCalledTimes(3);
});

test("a mismatched import reply cannot replace counts or clear manual input", async () => {
  const user = userEvent.setup();
  emptyLibrary();
  vi.mocked(invoke).mockResolvedValueOnce({
    request: "obsolete",
    session: "other",
    games: "50",
    studies: "0",
  });
  render(<App />);
  await screen.findByText("Пока нет партий");
  await user.click(screen.getByRole("button", { name: "Вручную" }));
  const field = screen.getByRole("textbox");
  await user.type(field, "e4 e5");
  await user.click(screen.getByRole("button", { name: "Импортировать" }));
  await screen.findByRole("alert");
  screen.getByText("Пока нет партий");
  screen.getByDisplayValue("e4 e5");
  expect(vi.mocked(invoke).mock.calls[1]).toMatchObject([
    "local_library",
    { input: { source: { kind: "Manual", raw: "e4 e5" }, revision: "0" } },
  ]);
});
