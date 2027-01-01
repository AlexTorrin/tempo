import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { rootView } from "./fixtures/workspace";
import { compactLayout } from "./fixtures/layout";
import type { WorkspaceView } from "../src/shared/ipc";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
compactLayout();
const { App } = await import("../src/app/App");
beforeEach(() => {
  const bounds = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect");
  bounds.mockReturnValue(new DOMRect(100, 100, 320, 320));
  return () => bounds.mockRestore();
});
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

const temporary: WorkspaceView = {
  ...rootView,
  temporary: true,
  revision: "0",
  game: "",
  record: "",
  label: "",
  comments: "",
  node: "t:0",
  path: [{ node: "t:0", ply: 0, san: null, hypothesis: false }],
  children: [],
};
const moved: WorkspaceView = {
  ...temporary,
  effects: {
    targets: ["d5", "f5"],
    gained: ["d5", "f5"],
    lost: [],
    defended: [],
    replies: [],
    cover_lost: ["e1 · e2"],
  },
  revision: "1",
  node: "t:1",
  parent: "t:0",
  fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1",
  white: false,
  legal: ["e7e5"],
  path: [
    ...temporary.path,
    { node: "t:1", ply: 1, san: "e4", hypothesis: true },
  ],
};

function reply(
  args: unknown,
  view: WorkspaceView,
  notice = "Ready",
  boardNotice = "Ready",
) {
  const { input } = args as { input: object };
  return {
    ...input,
    revision: "0",
    games: "0",
    studies: "0",
    notice,
    rows: [],
    entries: [],
    collections: [],
    next: null,
    board: { revision: view.revision, notice: boardNotice, view },
  };
}

test("auto evaluation selects the engine, follows the board, ignores late scores and stops on demand", async () => {
  const user = userEvent.setup();
  const searches: string[] = [];
  const cancelled: string[] = [];
  let finish: () => void = () => {
    throw new Error("Missing search");
  };
  let first = "";
  let view = temporary;
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "get_app_info") return { version: "1", platform: "linux" };
    const { input } = args as {
      input: {
        request: string;
        revision: string;
        board?: unknown;
        action: {
          Select?: unknown;
          Cancel?: { target: string };
          Analyze?: { pass: null };
        };
      };
    };
    if (command === "local_library") {
      if (input.board)
        view = view === temporary ? moved : { ...temporary, revision: "2" };
      return reply(args, view);
    }
    if (input.action.Select) return { ...input, result: "Selected" };
    if (input.action.Cancel) {
      cancelled.push(input.action.Cancel.target);
      return { ...input, result: "Cancelled" };
    }
    expect(input.action.Analyze).toMatchObject({
      pass: null,
      nodes: 20000,
      multipv: 5,
    });
    searches.push(input.revision);
    const result = {
      Complete: {
        id: null,
        white: input.revision === "0",
        lines: [
          { score: { Cp: 34 }, moves: ["e7e5", "g1f3"], san: ["e5", "Nf3"] },
        ],
      },
    };
    if (searches.length === 1) {
      first = input.request;
      return new Promise((resolve) => {
        finish = () => resolve({ ...input, result });
      });
    }
    if (searches.length === 2) return { ...input, result: "Busy" };
    return { ...input, result };
  });
  render(<App />);
  const toggle = () => screen.getByRole("switch", { name: "Автооценка" });
  await screen.findByLabelText("Оценка позиции");
  expect(toggle().getAttribute("aria-checked")).toBe("false");
  await user.click(toggle());
  await user.click(await screen.findByText("Выбрать Stockfish"));
  await user.click(screen.getByRole("button", { name: "Анализ" }));
  await screen.findByText("Считаю оценку…");
  await user.type(screen.getByLabelText(/Ход в UCI/), "e2e4{Enter}");
  await screen.findByRole("button", { name: "Сыграть до хода: 2. Nf3" });
  expect(cancelled).toEqual([first]);
  expect(searches).toEqual(["0", "1", "1"]);
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("-0.34");
  await user.click(toggle());
  expect(toggle().getAttribute("aria-checked")).toBe("false");
  screen.getByRole("region", { name: "Доска партии" }).focus();
  await user.keyboard("{Home}");
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("—");
  expect(searches).toHaveLength(3);
});

test("Settings selects Stockfish before opening a game and retains the session on cancellation", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, temporary)),
    )
    .mockResolvedValueOnce({ version: "1", platform: "linux" })
    .mockImplementationOnce((_, args) =>
      Promise.resolve({
        ...(args as { input: object }).input,
        result: "Selected",
      }),
    )
    .mockResolvedValueOnce({ version: "1", platform: "linux" })
    .mockImplementationOnce((_, args) =>
      Promise.resolve({
        ...(args as { input: object }).input,
        result: "Cancelled",
      }),
    );
  render(<App />);
  await screen.findByRole("region", { name: "Доска партии" });
  expect(screen.getByRole("button", { current: "page" }).textContent).toBe(
    "Анализ",
  );
  expect(screen.queryByRole("heading", { name: "Анализ" })).toBeNull();
  expect(screen.queryByText("Временная доска")).toBeNull();
  expect(
    screen.queryByRole("button", { name: "Перевернуть доску" }),
  ).toBeNull();
  expect(screen.queryByRole("button", { name: "Импортировать" })).toBeNull();
  const settings = screen.getByRole("button", { name: "Настройки" });
  await user.click(settings);
  await user.click(screen.getByText("Выбрать Stockfish"));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { revision: "0", action: { Select: { english: false } } },
  });
  const threads = screen.getByLabelText("Потоки");
  await user.clear(threads);
  await user.type(threads, "3");
  await user.click(screen.getByRole("button", { name: "Партии" }));
  expect(screen.queryByText("Анализировать позицию")).toBeNull();
  await user.click(settings);
  expect(screen.getByLabelText<HTMLInputElement>("Потоки").value).toBe("3");
  await user.click(screen.getByText("Выбрать Stockfish"));
  await screen.findByText("Отменено");
  screen.getByText("Выбор Stockfish сохранён");
});

test("default board submits Rust-guarded input, retains an illegal draft and labels temporary hypotheses", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, temporary)),
    )
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, temporary, "Ready", "Illegal")),
    )
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, moved)))
    .mockImplementationOnce((_, args) =>
      Promise.resolve(
        reply(args, {
          ...temporary,
          revision: "2",
          children: [moved.path[1]],
        }),
      ),
    )
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, { ...moved, revision: "3" })),
    );
  render(<App />);
  await screen.findByRole("region", { name: "Доска партии" });
  expect(
    screen
      .getByRole("button", { name: "Сохранить как партию" })
      .hasAttribute("disabled"),
  ).toBe(true);
  expect(screen.queryByText(/Источник #/)).toBeNull();
  expect(screen.queryByText(/Настроить Stockfish/)).toBeNull();
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("—");
  const input = screen.getByLabelText(/Ход в UCI/);
  await user.type(input, "e2e5{Enter}");
  await screen.findByText(/Нелегальный ход. Доска/);
  expect((input as HTMLInputElement).value).toBe("e2e5");
  await user.clear(input);
  await user.type(input, "e2e4{Enter}");
  const list = screen.getByRole("region", { name: "Ходы" });
  await within(list).findByRole("button", { name: "1 · e4 · Гипотеза" });
  const comment = screen.getByRole("region", { name: "Комментарий к ходу" });
  within(comment).getByText(/Усилить давление на центр: d5/);
  within(comment).getByText(/Усилен контроль/);
  within(comment).getByText(/Ослаблено пешечное/);
  await user.click(screen.getByText("Какие риски?"));
  within(screen.getByRole("log")).getByText(/Ослаблено пешечное/);
  expect(
    screen
      .getByRole("button", { name: "Сохранить как партию" })
      .hasAttribute("disabled"),
  ).toBe(false);
  const board = screen.getByRole("region", { name: "Доска партии" });
  board.focus();
  await user.keyboard("{Home}");
  expect(screen.queryByText(/Ослаблено пешечное/)).toBeNull();
  await user.click(
    await within(list).findByRole("button", { name: "1 · e4 · Гипотеза" }),
  );
  expect(vi.mocked(invoke).mock.calls.at(-1)?.[1]).toMatchObject({
    input: { board: { revision: "2", action: { Select: { node: "t:1" } } } },
  });
  expect(
    vi
      .mocked(invoke)
      .mock.calls.every(([command]) => command === "local_library"),
  ).toBe(true);
});

test("explicit save failure retains the line and retries only on request without opening a source", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, moved)))
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, moved, "TemporarySaveFailed")),
    )
    .mockImplementationOnce((_, args) =>
      Promise.resolve({
        ...reply(args, moved, "TemporarySaved"),
        revision: "1",
        games: "1",
      }),
    );
  render(<App />);
  const save = await screen.findByRole("button", {
    name: "Сохранить как партию",
  });
  await user.click(save);
  await screen.findByText(/Не удалось сохранить вариант/);
  screen.getByText(moved.fen);
  expect(vi.mocked(invoke).mock.calls).toHaveLength(2);
  expect(vi.mocked(invoke).mock.calls[1][1]).toMatchObject({
    input: {
      revision: "0",
      action: { SaveTemporary: { board: "1" } },
      board: null,
      source: null,
    },
  });
  await user.click(save);
  await screen.findByText(/Сохранено в библиотеке/);
  screen.getByRole("region", { name: "Доска партии" });
  screen.getByText(moved.fen);
  expect(vi.mocked(invoke).mock.calls).toHaveLength(3);
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("—");
});

test("a late source reply cannot replace the default selection", async () => {
  const user = userEvent.setup();
  let resolveSearch: (value: unknown) => void = () => undefined;
  let searchArgs: unknown;
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, rootView)))
    .mockImplementationOnce((_, args) => {
      searchArgs = args;
      return new Promise((resolve) => {
        resolveSearch = resolve;
      });
    })
    .mockImplementationOnce((_, args) =>
      Promise.resolve(
        reply(args, {
          ...temporary,
          revision: "2",
        }),
      ),
    );
  render(<App />);
  await screen.findByText(rootView.fen);
  await user.click(screen.getByRole("button", { name: "Партии" }));
  await user.click(screen.getByRole("button", { name: "Найти" }));
  await user.click(screen.getByRole("button", { name: "Временная доска" }));
  await screen.findByRole("button", { name: "Сохранить как партию" });
  await act(async () => {
    resolveSearch(reply(searchArgs, rootView));
    await Promise.resolve();
  });
  screen.getByRole("button", { name: "Сохранить как партию" });
  expect(
    screen.queryByRole("button", { name: "Предыдущий источник" }),
  ).toBeNull();
  expect(vi.mocked(invoke).mock.calls[2][1]).toMatchObject({
    input: { board: { revision: "1", action: "Default" } },
  });
});

test("temporary mode keeps coach history and explicit source opening without offering a position explanation", async () => {
  const user = userEvent.setup();
  let opened = false;
  vi.mocked(invoke).mockImplementation((command, args) => {
    const { input } = args as { input: { action: string } };
    if (command === "local_library")
      return Promise.resolve({
        ...reply(args, opened ? { ...rootView, revision: "2" } : moved),
        accounts: [
          {
            id: "1",
            site: "Lichess",
            username: "Alice",
            minutes: null,
            white: "0",
            black: "1",
          },
        ],
      });
    if (input.action === "History")
      return Promise.resolve({
        ...input,
        events: [],
        result: "History",
        archive: { List: [] },
      });
    opened = true;
    return Promise.resolve({
      ...input,
      events: [],
      result: { Opened: { revision: "2", white: false, utc: "1767268800" } },
    });
  });
  render(<App />);
  await screen.findByRole("region", { name: "Доска партии" });
  expect(
    screen.queryByRole("button", { name: "Покажи проверенный вариант" }),
  ).toBeNull();
  await user.click(screen.getByRole("button", { name: "Тренер" }));
  await user.click(screen.getByRole("button", { name: "Сохранённые диалоги" }));
  await screen.findByText("Сохранённых диалогов пока нет.");
  await user.click(
    screen.getByRole("button", {
      name: "Открой моё последнее поражение в рапиде",
    }),
  );
  await user.click(screen.getByRole("button", { name: "Анализ" }));
  await screen.findByRole("region", { name: "Доска партии" });
  screen.getByRole("button", { name: "Покажи проверенный вариант" });
});
