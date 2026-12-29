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

test("the library starts empty and Settings uses the desktop response", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockResolvedValue({ version: "3.2.1", platform: "linux" });
  render(<App />);
  screen.getByText("Пока нет партий");
  expect(invoke).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Настройки" }));
  expect(invoke).toHaveBeenCalledWith("get_app_info");
  await screen.findByText("3.2.1");
  screen.getByText("linux");
});

test("a rejected request can be retried from the keyboard", async () => {
  const user = userEvent.setup();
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
  expect(invoke).toHaveBeenCalledTimes(2);
});
