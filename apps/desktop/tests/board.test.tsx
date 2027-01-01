import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { WorkspaceView } from "../src/shared/ipc";
import { rootView } from "./fixtures/workspace";
import { compactLayout } from "./fixtures/layout";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
compactLayout();
const { App } = await import("../src/app/App");
beforeEach(() => {
  // Keep the resize handle away from user-event's default pointer (0, 0).
  const bounds = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect");
  bounds.mockReturnValue(new DOMRect(100, 100, 320, 320));
  return () => bounds.mockRestore();
});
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
    board: { revision: view.revision, notice, view },
  };
}

function engineReply(args: unknown, result: unknown) {
  const { input } = args as { input: object };
  return Promise.resolve({ ...input, result });
}

async function openAnalysis(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Анализ" }));
  const details = screen.queryByText("Stockfish и разбор партии");
  if (details?.getAttribute("aria-expanded") === "false")
    await user.click(details);
}

async function configureEngine(user: ReturnType<typeof userEvent.setup>) {
  expect(screen.queryByText("Выбрать Stockfish")).toBeNull();
  await user.click(await screen.findByText("Настроить Stockfish"));
  await user.click(await screen.findByText("Выбрать Stockfish"));
  await screen.findByText("Выбор Stockfish сохранён");
}

const card = {
  Card: {
    overlay: "4",
    run: "42",
    length: 2,
    san: "e4",
    uci: "e2e4",
    compare: true,
    predict: false,
  },
};

test("coach asks for an ambiguous account and reloads the opened source", async () => {
  const user = userEvent.setup();
  const accounts = ["Alice", "Bob"].map((username, i) => ({
    id: String(i + 1),
    username,
    site: "Lichess",
    white: "1",
    black: "1",
    minutes: null,
  }));
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) =>
      Promise.resolve({
        ...reply(args),
        accounts,
        board: { revision: "0", notice: "Ready", view: null },
      }),
    )
    .mockImplementationOnce((_, args) => coachReply(args, "ChooseAccount"))
    .mockImplementationOnce((_, args) =>
      coachReply(args, {
        Opened: { revision: "1", white: false, utc: "1767268800" },
      }),
    )
    .mockImplementationOnce((_, args) =>
      Promise.resolve({ ...reply(args), accounts }),
    );
  render(<App />);
  await user.click(screen.getByRole("button", { name: "Тренер" }));
  const loss = await screen.findByText(
    "Открой моё последнее поражение в рапиде",
  );
  await user.click(loss);
  await screen.findByText(/Выберите аккаунт и повторите запрос/);
  await user.selectOptions(screen.getByLabelText("Аккаунт для разбора"), "2");
  await user.click(loss);
  await screen.findByText(rootView.fen);
  screen.getByText(/Вы играли чёрными/);
  expect(vi.mocked(invoke).mock.calls[2][1]).toMatchObject({
    input: { account: "2", action: "Loss", revision: "0" },
  });
});

function coachReply(args: unknown, result: unknown) {
  const { input } = args as { input: object };
  return Promise.resolve({
    ...input,
    result,
    events: [{ sequence: "9", millis: "5", stage: { Tool: "board.annotate" } }],
  });
}

test("recover a saved branch, fork by turn ID and keep archived text inert", async () => {
  const user = userEvent.setup();
  const branch = { id: "14", parent: null, count: "1" };
  const turns = [
    { id: "93", player: "Original", coach: "<img src=x> board.play +9" },
  ];
  const replies = [
    { result: "Stale" },
    { archive: { List: [branch] } },
    { archive: { Saved: { branch, turns } } },
    {
      archive: {
        Saved: { branch: { ...branch, id: "15", parent: "14" }, turns },
      },
    },
    { archive: { List: [] } },
  ];
  const actions: object[] = [];
  vi.mocked(invoke).mockImplementation((cmd, args) => {
    if (cmd === "local_library")
      return Promise.resolve({
        ...reply(args),
        revision: actions.length >= 4 ? "2" : "1",
      });
    const { input } = args as { input: object };
    actions.push(input);
    if (actions.length === 1) return Promise.reject(new Error("transport"));
    return Promise.resolve({
      ...input,
      result: "History",
      events: [],
      ...replies.shift(),
    });
  });
  render(<App />);
  await user.click(screen.getByRole("button", { name: "Тренер" }));
  const list = await screen.findByText("Сохранённые диалоги");
  await user.click(list);
  await screen.findByText(/Не удалось подтвердить изменение/);
  await user.click(list);
  await screen.findByText(/Обновите список диалогов/);
  await user.click(list);
  await user.click(await screen.findByText("Продолжить ветку #14"));
  await screen.findByText(turns[0].coach);
  expect(document.querySelector("bdi img")).toBeNull();
  expect(screen.queryByText("Показать следующий ход")).toBeNull();
  await user.click(screen.getByText("Создать ветку после ответа 1"));
  await screen.findByText(/Текущая ветка #15/);
  expect(actions.at(-1)).toMatchObject({
    branch: "14",
    action: { Fork: "93" },
    library: "2",
    revision: rootView.revision,
  });
  await user.click(screen.getByText("Новый диалог"));
  expect(screen.queryByText(turns[0].coach)).toBeNull();
  await user.click(list);
  await screen.findByText(/Сохранённых диалогов пока нет/);
  expect(actions.at(-1)).toMatchObject({ branch: null });
});

test("a failed archive write leaves the verified preview available without retrying", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockImplementation(async (cmd, args) =>
    cmd === "local_library"
      ? reply(args)
      : { ...(await coachReply(args, card)), archive: "Unsaved" },
  );
  render(<App />);
  await user.click(await screen.findByText("Покажи проверенный вариант"));
  await screen.findByText(/Ответ не сохранён/);
  screen.getByText("Показать следующий ход");
  expect(
    vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "coach"),
  ).toHaveLength(1);
});

test("coach recovers, shows evidence and exits the verified preview with Escape", async () => {
  const user = userEvent.setup();
  const fen = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1";
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args)))
    .mockRejectedValueOnce(new Error("lost"))
    .mockImplementationOnce((_, args) => coachReply(args, card))
    .mockImplementationOnce((_, args) =>
      coachReply(args, {
        Frame: { sequence: "5", steps: 1, fen, san: "e4", uci: "e2e4" },
      }),
    )
    .mockImplementationOnce((_, args) => coachReply(args, "Restored"));
  render(<App />);
  const ask = await screen.findByText("Покажи проверенный вариант");
  await user.click(ask);
  await screen.findByText(/Запрос не выполнен/);
  await user.click(ask);
  await screen.findByText(/Сравните две позиции/);
  await openAnalysis(user);
  await user.click(screen.getByRole("button", { name: "Тренер" }));
  await openAnalysis(user);
  screen.getByText(/Сравните две позиции/);
  screen.getByText(/board.annotate/);
  screen.getByText(/e4 \(e2e4\)/);
  expect(document.querySelector(".board-surface svg line")).not.toBeNull();
  await user.click(screen.getByText("Показать следующий ход"));
  await screen.findByText(fen);
  expect(document.querySelector(".board-surface svg line")).not.toBeNull();
  expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
  expect(screen.getByLabelText("FEN варианта").textContent).toBe(fen);
  expect(screen.getByLabelText(/Ход в UCI/).matches(":disabled")).toBe(false);
  await user.keyboard("{Escape}");
  await screen.findByText(rootView.fen);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: {
      action: { Seek: { sequence: "5", steps: 0, run: "42", overlay: "4" } },
    },
  });
  expect(screen.queryByText("Показать следующий ход")).toBeNull();
  expect(document.activeElement).toBe(ask);
});

test("a late coach card after cancellation cannot start playback", async () => {
  const user = userEvent.setup();
  let finish: () => void = () => {
    throw new Error("Missing turn");
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args)))
    .mockImplementationOnce(
      (_, args) =>
        new Promise((resolve) => {
          finish = () => resolve(coachReply(args, card));
        }),
    )
    .mockImplementation((_, args) => coachReply(args, "Progress"));
  render(<App />);
  await user.click(await screen.findByText("Покажи проверенный вариант"));
  await user.click(screen.getByText("Отменить запрос"));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { action: "Cancel" },
  });
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  await screen.findByText(/Запрос отменён/);
  expect(screen.queryByText("Показать следующий ход")).toBeNull();
  screen.getByText(rootView.fen);
});

test.each(["move", "illegal", "history"])(
  "preview preserves UCI drafts and rejects late playback after %s",
  async (operation) => {
    const user = userEvent.setup();
    let finish: () => void = () => {
      throw new Error("Missing seek");
    };
    const boardWrites: unknown[] = [];
    vi.mocked(invoke).mockImplementation((cmd, args) => {
      const { input } = args as {
        input: { action?: object | string; board?: { action: object } };
      };
      if (cmd === "local_library") {
        if (input.board) boardWrites.push(input.board);
        return Promise.resolve(
          reply(args, rootView, operation === "illegal" ? "Illegal" : "Ready"),
        );
      }
      if (typeof input.action === "object" && "Seek" in input.action)
        return new Promise((resolve) => {
          finish = () =>
            resolve(
              coachReply(args, {
                Frame: {
                  sequence: "5",
                  steps: 1,
                  fen: "obsolete preview",
                  san: "e4",
                  uci: "e2e4",
                },
              }),
            );
        });
      return coachReply(args, input.action === "Cancel" ? "Cancelled" : card);
    });
    render(<App />);
    const uci = await screen.findByLabelText(/Ход в UCI/);
    await user.type(uci, "c2c4");
    await user.click(screen.getByText("Покажи проверенный вариант"));
    expect((uci as HTMLInputElement).value).toBe("c2c4");
    await user.click(screen.getByText("Показать следующий ход"));
    if (operation === "history") {
      const workspace = screen.getByRole("region", { name: "Доска партии" });
      act(() => workspace.focus());
      await user.keyboard("{Home}");
    } else await user.click(screen.getByText("Сделать пробный ход"));
    expect(boardWrites).toEqual([
      {
        revision: rootView.revision,
        action: operation === "history" ? "First" : { Play: { uci: "c2c4" } },
      },
    ]);
    await act(async () => {
      finish();
      await Promise.resolve();
    });
    expect(screen.queryByText("obsolete preview")).toBeNull();
    expect(screen.queryByText("Показать следующий ход")).toBeNull();
    expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
    expect(document.querySelectorAll("cg-board")).toHaveLength(1);
  },
);

test.each(["lost close", "pending seek"])(
  "Escape returns focus and discards preview on %s",
  async (failure) => {
    const user = userEvent.setup();
    let finish: () => void = () => {
      throw new Error("Missing seek");
    };
    vi.mocked(invoke).mockImplementation((cmd, args) => {
      if (cmd === "local_library") return Promise.resolve(reply(args));
      const { input } = args as { input: { action: object | string } };
      if (typeof input.action === "object" && "Seek" in input.action) {
        if (failure === "lost close") return Promise.reject(new Error("lost"));
        return new Promise((resolve) => {
          finish = () => resolve(coachReply(args, card));
        });
      }
      return coachReply(args, input.action === "Cancel" ? "Cancelled" : card);
    });
    render(<App />);
    const ask = await screen.findByText("Покажи проверенный вариант");
    await user.click(ask);
    const next = screen.getByText("Показать следующий ход");
    if (failure === "pending seek") await user.click(next);
    else act(() => next.focus());
    await user.keyboard("{Escape}");
    if (failure === "pending seek")
      await act(async () => {
        finish();
        await Promise.resolve();
      });
    expect(document.activeElement).toBe(ask);
    expect(screen.queryByText("Показать следующий ход")).toBeNull();
    expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
    expect(screen.getByLabelText(/Ход в UCI/).matches(":disabled")).toBe(false);
  },
);

async function exerciseHighlights(user: ReturnType<typeof userEvent.setup>) {
  const count = vi.mocked(invoke).mock.calls.length;
  const toggle = screen.getByText("Доска сравнения");
  expect(document.querySelectorAll("cg-board")).toHaveLength(1);
  await user.click(toggle);
  expect(document.querySelectorAll("cg-board")).toHaveLength(2);
  screen.getByRole("button", { name: /Фигура на поле Pe2: 1 → —/ });
  const fact = screen.getByText(/Возможный мотив.*Вилка/);
  await user.hover(fact);
  screen.getByText(/Выделенные поля: e5/);
  expect(document.querySelector(".diff-board circle")).toBeTruthy();
  await user.unhover(fact);
  expect(screen.queryByText(/Выделенные поля/)).toBeNull();
  act(() => fact.focus());
  screen.getByText(/Выделенные поля: e5/);
  await user.keyboard("{Enter}{Tab}");
  expect(fact.getAttribute("aria-pressed")).toBe("true");
  screen.getByLabelText("Доска сравнения: До хода");
  screen.getByText(/Выделенные поля: e2/);
  await user.keyboard("{Tab}");
  screen.getByText(/Выделенные поля: e5/);
  await user.click(
    screen.getByText("Выбор движка: d4", { selector: "button" }),
  );
  screen.getByLabelText("Доска сравнения: Выбор движка: d4");
  expect(screen.queryByText(/Выделенные поля/)).toBeNull();
  await user.keyboard("{ArrowLeft}");
  screen.getByLabelText("Доска сравнения: Сыграно: e4");
  await user.keyboard("{Home}");
  screen.getByLabelText("Доска сравнения: До хода");
  await user.click(screen.getByText("Перевернуть доску сравнения"));
  expect(document.querySelector(".diff-board .orientation-black")).toBeTruthy();
  await user.keyboard("{Escape}");
  expect(document.activeElement).toBe(toggle);
  expect(document.querySelectorAll("cg-board")).toHaveLength(1);
  expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
  expect(vi.mocked(invoke).mock.calls).toHaveLength(count);
}

test("comparison retries, withholds unsupported gains and ignores obsolete selections", async () => {
  const user = userEvent.setup();
  const row = {
    before: "s:1",
    node: "s:2",
    checkpoint: "15",
    white: true,
    uci: "e2e4",
    decision: "Unavailable",
  };
  const report = {
    Report: {
      classifier: "tempo-wdl-v1",
      white: [0, 1],
      black: [0, 0],
      plies: [row],
    },
  };
  const fact = {
    white: true,
    basis: "Candidate",
    feature: "Fork",
    notation: "Ne5",
    squares: ["e5"],
    before: null,
    after: 1,
  };
  const played = {
    before_fen: rootView.fen,
    after_fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1",
    san: "e4",
    uci: "e2e4",
    run: "11",
    pv: 1,
    witness: [["e4"], 9],
    facts: [
      { ...fact, id: "f1" },
      {
        ...fact,
        id: "f2",
        basis: "Geometric",
        feature: "Occupies",
        notation: "Pe2",
        squares: ["e2"],
        before: 1,
        after: null,
      },
    ],
  };
  const comparison = {
    Comparison: {
      ...row,
      played,
      alternative: {
        ...played,
        after_fen:
          "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq d3 0 1",
        san: "d4",
        uci: "d2d4",
        run: "10",
        facts: [],
        witness: [["d4", "d5"], 0],
      },
    },
  };
  let finish: () => void = () => {
    throw new Error("Missing comparison");
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args)))
    .mockImplementationOnce((_, args) => engineReply(args, report))
    .mockRejectedValueOnce(new Error("lost"))
    .mockImplementationOnce((_, args) => engineReply(args, comparison))
    .mockImplementationOnce(
      (_, args) =>
        new Promise((resolve) => {
          finish = () => resolve(engineReply(args, comparison));
        }),
    )
    .mockImplementationOnce((_, args) =>
      engineReply(args, {
        Comparison: { ...comparison.Comparison, checkpoint: "16" },
      }),
    );
  render(<App />);
  await openAnalysis(user);
  await user.click(await screen.findByText("Загрузить сохранённый разбор"));
  const button = await screen.findByText("Сравнить ход 1 · e2e4");
  await user.click(button);
  await user.click(await screen.findByText("Повторить"));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { action: { Compare: { node: "s:2", checkpoint: "15" } } },
  });
  await screen.findByText(/Нет проверенного ответа/);
  expect(screen.queryByText(/\+9/)).toBeNull();
  expect(screen.getByText(/Возможный мотив.*Вилка/).dataset.fact).toBe("f1");
  screen.getByText("d4 d5");
  await exerciseHighlights(user);
  await user.click(button);
  await user.click(button);
  await user.click(button);
  await user.click(button);
  await screen.findByText(/Разбор изменился/);
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  expect(screen.queryByText("d4 d5")).toBeNull();
});

test("guided review hides answers, rejects a foreign wait and isolates keyboard play", async () => {
  const user = userEvent.setup();
  const row = {
    node: "s:2",
    before: "s:1",
    white: true,
    uci: "e2e4",
    checkpoint: "8",
    decision: "Uncertain",
  };
  const report = {
    Report: {
      classifier: "tempo-wdl-v1",
      white: [0, 1],
      black: [0, 0],
      plies: [row],
    },
  };
  const question = {
    revision: "1",
    fen: rootView.fen,
    white: true,
    legal: rootView.legal,
    wait: "7",
    stage: 0,
    hint: null,
    feedback: null,
  };
  const line = {
    frames: [
      ["e4", "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1"],
    ],
    run: "43",
    pv: 1,
    facts: [],
  };
  const feedback = {
    trial: line,
    source: line,
    best: line,
    source_loss: null,
    trial_loss: null,
    accepted: null,
  };
  const answers = [
    {
      result: { Lesson: question },
      archive: {
        Saved: {
          branch: { id: "4", count: "1" },
          turns: [{ id: "1", player: "why", coach: "secret" }],
        },
      },
    },
    { result: { Lesson: { ...question, wait: "9", hint: "secret" } } },
    { result: { Lesson: { ...question, feedback } } },
    { result: "Failed" },
    { result: { Takeaway: "12" } },
    { result: "Restored" },
  ];
  const actions: object[] = [];
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === "get_app_info") return { version: "1", platform: "linux" };
    const { input } = args as { input: object };
    if (cmd === "local_library") {
      expect(input).toMatchObject({ board: null });
      return reply(args);
    }
    if (cmd === "stockfish")
      return engineReply(
        args,
        "action" in input && input.action === "Report" ? report : "Selected",
      );
    actions.push(input);
    return { ...input, ...answers.shift() };
  });
  render(<App />);
  await openAnalysis(user);
  await user.click(await screen.findByText("Загрузить сохранённый разбор"));
  const ask = await screen.findByText("Почему изменилась позиция? · 1");
  expect(ask.hasAttribute("disabled")).toBe(true);
  await configureEngine(user);
  await openAnalysis(user);
  await user.click(screen.getByText("Загрузить сохранённый разбор"));
  await user.click(await screen.findByText("Почему изменилась позиция? · 1"));
  await screen.findByText(/Как бы вы сыграли/);
  expect(screen.queryByText("Спорная оценка")).toBeNull();
  expect(screen.queryByText(rootView.comments)).toBeNull();
  await user.click(screen.getByText("Показать подсказку"));
  await screen.findByRole("alert");
  expect(screen.queryByText(/secret/)).toBeNull();
  await user.type(screen.getByLabelText(/Ход в UCI/), "e2e4{Enter}");
  await screen.findByText(/Данных для оценки/);
  expect(actions.at(-1)).toMatchObject({
    branch: "4",
    action: {
      Guide: { Update: { wait: "7", stage: 0, step: { Try: "e2e4" } } },
    },
  });
  await user.click(screen.getByText("Показать следующий ход"));
  screen.getByText(line.frames[0][1]);
  await user.type(screen.getByLabelText("Вывод из урока"), "Check replies");
  await user.click(screen.getByText("Сохранить вывод с позицией"));
  await screen.findByText(/Запрос не выполнен/);
  expect(
    screen.getByLabelText<HTMLTextAreaElement>("Вывод из урока").value,
  ).toBe("Check replies");
  await user.click(screen.getByText("Сохранить вывод с позицией"));
  await screen.findByText("Вывод сохранён #12");
  expect(actions.at(-1)).toMatchObject({
    action: {
      Guide: { Update: { wait: "7", step: { Save: "Check replies" } } },
    },
  });
  await user.keyboard("{Escape}");
  await screen.findByText(rootView.comments);
  screen.getByText(rootView.fen);
  expect(actions).toHaveLength(6);
});

test("previous examples render inert notes, handle stale links and open by note ID", async () => {
  const user = userEvent.setup();
  const note = {
    id: "12",
    text: "<script>Check replies</script>",
    origin: "Player",
    source: { game: "1", record: "1", node: "s:2" },
  };
  const results = [{ Examples: [] }, { Examples: [note] }, "Stale", "Restored"];
  const actions: object[] = [];
  vi.mocked(invoke).mockImplementation((cmd, args) => {
    if (cmd === "local_library") return Promise.resolve(reply(args));
    const { input } = args as { input: object };
    actions.push(input);
    return Promise.resolve({ ...input, result: results.shift() });
  });
  render(<App />);
  await user.click(screen.getByRole("button", { name: "Тренер" }));
  await user.click(await screen.findByText("Найти предыдущие примеры"));
  await screen.findByText(/Выводов с такой фразой/);
  await user.type(
    screen.getByLabelText("Точная фраза в ваших выводах"),
    "Check replies",
  );
  await user.click(screen.getByText("Найти предыдущие примеры"));
  await screen.findByText(note.text);
  expect(document.querySelector("script")).toBeNull();
  const open = screen.getByText("Открыть исходную позицию #12 · s:2");
  await user.click(open);
  await screen.findByText(/Позиция или библиотека изменилась/);
  screen.getByText(rootView.fen);
  await user.click(open);
  expect(actions.at(-1)).toMatchObject({ action: { Example: "12" } });
  expect(actions[1]).toMatchObject({ action: { Examples: "Check replies" } });
});

test("partial review withholds scores, retries refresh and ignores a late report", async () => {
  const user = userEvent.setup();
  const report = {
    Report: {
      classifier: "tempo-wdl-v1",
      white: [0, 1],
      black: [0, 1],
      plies: [
        {
          before: "s:1",
          node: "s:2",
          white: true,
          uci: "e2e4",
          decision: "Uncertain",
        },
        {
          before: "s:2",
          node: "s:4",
          white: false,
          uci: "e7e5",
          decision: "Unavailable",
        },
      ],
    },
  };
  let finish: () => void = () => {
    throw new Error("Missing request");
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) => Promise.resolve(reply(args)))
    .mockResolvedValueOnce({ version: "1", platform: "linux" })
    .mockImplementationOnce((_command, args) => engineReply(args, "Selected"))
    .mockImplementationOnce((_command, args) => engineReply(args, report))
    .mockRejectedValueOnce(new Error("lost"))
    .mockImplementationOnce(
      (_command, args) =>
        new Promise((resolve) => {
          finish = () => resolve(engineReply(args, report));
        }),
    )
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, { ...rootView, revision: "2", record: "7" })),
    )
    .mockImplementationOnce((_command, args) => engineReply(args, "Cancelled"));
  render(<App />);
  await openAnalysis(user);
  await configureEngine(user);
  await openAnalysis(user);
  await user.click(screen.getByText("Быстрый разбор"));
  await screen.findByText("Спорная оценка");
  screen.getByText(/Нет сопоставимых данных/);
  expect(document.querySelector(".review-chart circle")).toBeNull();
  const refresh = screen.getByText("Пересчитать 2 · e7e5");
  await user.click(refresh);
  await screen.findByRole("alert");
  await user.click(refresh);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { action: { Analyze: { pass: { Refresh: { node: "s:4" } } } } },
  });
  await user.click(screen.getByRole("button", { name: "1 · d4 · Из PGN" }));
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  expect(screen.queryByText("Спорная оценка")).toBeNull();
});

test("auto evaluation works with the review closed and disabling it cancels the selected ply", async () => {
  const user = userEvent.setup();
  const moved = {
    ...rootView,
    revision: "2",
    node: "s:2",
    path: [...rootView.path, rootView.children[0]],
    children: [],
  };
  let target = "";
  let finish: () => void = () => {
    throw new Error("Missing search");
  };
  const score = {
    Complete: {
      id: "7",
      white: true,
      depth: 18,
      lines: [
        {
          score: { Cp: 22 },
          moves: ["e2e4", "e7e5", "g1f3"],
          san: ["e4", "e5", "Nf3"],
        },
        { score: { Cp: 20 }, moves: ["d2d4"], san: ["d4"] },
        { score: { Cp: 16 }, moves: ["g1f3"], san: ["Nf3"] },
        { score: { Cp: 10 }, moves: ["c2c4"], san: ["c4"] },
        { score: { Cp: 0 }, moves: ["b1c3"], san: ["Nc3"] },
      ],
    },
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args)))
    .mockResolvedValueOnce({ version: "1", platform: "linux" })
    .mockImplementationOnce((_, args) => engineReply(args, "Selected"))
    .mockImplementationOnce((_, args) => engineReply(args, score))
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, moved)))
    .mockImplementationOnce(
      (_, args) =>
        new Promise((resolve) => {
          target = (args as { input: { request: string } }).input.request;
          finish = () => resolve(engineReply(args, score));
        }),
    )
    .mockImplementationOnce((_, args) => engineReply(args, "Cancelled"));
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Настройки" }));
  await user.click(await screen.findByText("Выбрать Stockfish"));
  await user.click(screen.getByRole("button", { name: "Анализ" }));
  const toggle = screen.getByRole("switch", { name: "Автооценка" });
  await user.click(toggle);
  const knight = await screen.findByRole("button", {
    name: "Сыграть до хода: 2. Nf3",
  });
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("+0.22");
  const lines = screen.getByRole("list", { name: /Варианты движка/ });
  expect(within(lines).getAllByRole("listitem")).toHaveLength(5);
  within(lines).getByText("+0.2");
  screen.getByText("Глубина 18");
  expect(
    screen.getByText("Stockfish и разбор партии").getAttribute("aria-expanded"),
  ).toBe("false");
  expect(within(lines).getAllByRole("button")).toHaveLength(7);
  await user.click(knight);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: {
      board: { action: { PlayLine: { moves: ["e2e4", "e7e5", "g1f3"] } } },
    },
  });
  await screen.findByText("Считаю оценку…");
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { revision: "2", action: { Analyze: { pass: null, multipv: 5 } } },
  });
  await user.click(toggle);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { revision: "2", action: { Cancel: { target } } },
  });
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("—");
});

test("board navigation cancels the exact search and ignores late replies", async () => {
  const user = userEvent.setup();
  let finish: () => void = () => {
    throw new Error("Missing search");
  };
  let target = "";
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) => Promise.resolve(reply(args)))
    .mockResolvedValueOnce({ version: "1", platform: "linux" })
    .mockImplementationOnce((_command, args) => engineReply(args, "Selected"))
    .mockImplementationOnce((_command, args) => {
      target = (args as { input: { request: string } }).input.request;
      return new Promise((resolve) => {
        finish = () => {
          resolve(engineReply(args, "Terminal"));
        };
      });
    })
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, { ...rootView, revision: "2", black: true })),
    )
    .mockImplementationOnce((_command, args) => engineReply(args, "Cancelled"));
  render(<App />);
  await openAnalysis(user);
  await configureEngine(user);
  await openAnalysis(user);
  await user.click(screen.getByText("Анализировать позицию"));
  screen.getByText("Остановить анализ");
  await user.click(screen.getByRole("button", { name: "1 · d4 · Из PGN" }));
  await screen.findByText(/Чёрные снизу/);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { revision: "1", action: { Cancel: { target } } },
  });
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  expect(screen.queryByText(/Партия завершена/)).toBeNull();
});

test("engine retry keeps the budget and board, shows mate separately and clears on navigation", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) => Promise.resolve(reply(args)))
    .mockResolvedValueOnce({ version: "1", platform: "linux" })
    .mockImplementationOnce((_command, args) => engineReply(args, "Selected"))
    .mockImplementationOnce((_command, args) => engineReply(args, "Failed"))
    .mockImplementationOnce((_command, args) =>
      engineReply(args, {
        Complete: {
          name: "Stockfish test",
          white: true,
          depth: 5,
          nodes: "111",
          id: "42",
          cached: true,
          lines: [
            { score: { Mate: -3 }, moves: ["e2e4"], san: ["e4"] },
            { score: { Cp: 15 }, moves: ["c2c4"], san: ["c4"] },
          ],
        },
      }),
    )
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, { ...rootView, revision: "2", black: true })),
    );
  render(<App />);
  await openAnalysis(user);
  await configureEngine(user);
  const field = screen.getByLabelText("Варианты");
  await user.clear(field);
  await user.type(field, "9");
  await screen.findByRole("alert");
  await user.clear(field);
  await user.type(field, "2");
  await openAnalysis(user);
  expect(screen.queryByLabelText("Варианты")).toBeNull();
  await user.click(screen.getByText("Анализировать позицию"));
  await screen.findByText(/Анализ не удался/);
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("—");
  expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
  await user.click(screen.getByText("Повторить анализ"));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { revision: "1", action: { Analyze: { nodes: 20000, multipv: 2 } } },
  });
  await within(
    screen.getByRole("list", { name: /Варианты движка/ }),
  ).findByText("#-3");
  await vi.waitFor(() =>
    expect(document.querySelectorAll(".board-surface svg line")).toHaveLength(
      2,
    ),
  );
  screen.getByText("+0.15");
  screen.getByText(/Из кэша/);
  await user.click(screen.getByRole("button", { name: "Партии" }));
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("#-3");
  await openAnalysis(user);
  await user.click(screen.getByRole("button", { name: "1 · d4 · Из PGN" }));
  await screen.findByText(/Чёрные снизу/);
  expect(screen.queryByText("#-3")).toBeNull();
  await vi.waitFor(() =>
    expect(document.querySelectorAll(".board-surface svg line")).toHaveLength(
      0,
    ),
  );
  expect(screen.getByLabelText("Оценка позиции").textContent).toBe("—");
});

test("keyboard collection and export actions use the acknowledged source and retain drafts on failure", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) => Promise.resolve(reply(args)))
    .mockImplementationOnce((_command, args) =>
      Promise.resolve({ ...reply(args), notice: "CollectionFailed" }),
    )
    .mockImplementationOnce((_command, args) =>
      Promise.resolve({
        ...reply(args),
        collections: ["Training"],
        notice: "Collected",
        revision: "2",
      }),
    )
    .mockImplementationOnce((_command, args) =>
      Promise.resolve({ ...reply(args), notice: "ExportFailed" }),
    )
    .mockImplementationOnce((_command, args) =>
      Promise.resolve({ ...reply(args), exported: "/local/tempo.pgn" }),
    );
  render(<App />);
  await user.click(screen.getByRole("button", { name: "Партии" }));
  const field = await screen.findByLabelText(
    "Новая или существующая коллекция",
  );
  await user.type(field, "Training{Enter}");
  await screen.findByText(/Изменений нет/);
  screen.getByDisplayValue("Training");
  await user.click(
    screen.getByRole("button", { name: "Добавить в коллекцию" }),
  );
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: {
      revision: "1",
      action: { Collect: { name: "Training", game: "1", add: true } },
    },
  });
  await screen.findByText("Добавлено в коллекцию.");
  await user.selectOptions(screen.getByLabelText("Коллекция"), "Training");
  await user.click(screen.getByLabelText("Включить комментарии источника"));
  const button = screen.getByRole("button", { name: "Экспортировать PGN" });
  await user.click(button);
  await screen.findByText(/Не удалось экспортировать/);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: {
      revision: "2",
      action: { Export: { record: "1", revision: "1", comments: false } },
    },
  });
  await user.click(button);
  await screen.findByText(/PGN сохранён: \/local\/tempo.pgn/);
});

test("one move list selects exact occurrences and labels retained hypotheses", async () => {
  const user = userEvent.setup();
  const trial = { node: "h:1", san: "c4", ply: 1, hypothesis: true };
  const root = { ...rootView, children: [...rootView.children, trial] };
  const selected = {
    ...root,
    revision: "2",
    node: trial.node,
    parent: root.node,
    fen: "rnbqkbnr/pppppppp/8/8/2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1",
    white: false,
    legal: [],
    path: [...root.path, trial],
    children: [],
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, root)))
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, selected)))
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, { ...root, revision: "3" })),
    );
  render(<App />);
  const list = await screen.findByRole("region", { name: "Ходы" });
  expect(document.querySelector("#path-node")).toBeNull();
  expect(
    within(list).getByRole("button", { current: "step" }).textContent,
  ).toBe("Начальная позиция");
  await user.click(
    within(list).getByRole("button", { name: "1 · c4 · Гипотеза" }),
  );
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: { revision: "1", action: { Select: { node: "h:1" } } } },
  });
  const current = within(list).getByRole("button", { current: "step" });
  expect(current.getAttribute("aria-label")).toBe("1 · c4 · Гипотеза");
  expect(current.textContent).toContain("c4");
  expect(current.classList.contains("hypothesis-move")).toBe(true);
  expect(within(list).queryByText("Гипотеза")).toBeNull();
  screen.getByText("c4 · Гипотеза");
  screen.getByText(selected.fen);
  const first = within(list).getByRole("button", { name: "Начальная позиция" });
  first.focus();
  await user.keyboard("{Enter}");
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: { revision: "2", action: { Select: { node: "s:1" } } } },
  });
  expect(within(list).getByRole("list", { name: "Продолжения" })).toBeTruthy();
  within(list).getByRole("button", { name: "1 · c4 · Гипотеза" });
});

test("short alternatives stay inline and a third reply expands a single shared branch", async () => {
  const user = userEvent.setup();
  const edges: NonNullable<WorkspaceView["variations"]> = [];
  function add(
    parent: WorkspaceView["path"][number],
    san: string,
    uci: string,
  ) {
    const child = {
      node: `s:${edges.length + 2}`,
      san,
      ply: parent.ply + 1,
      hypothesis: false,
    };
    edges.push([parent.node, child, uci]);
    return child;
  }
  const root = rootView.path[0];
  const e4 = add(root, "e4", "e2e4");
  const e5 = add(e4, "e5", "e7e5");
  const nf3 = add(e5, "Nf3", "g1f3");
  const nc6 = add(nf3, "Nc6", "b8c6");
  add(nc6, "c3", "c2c3");
  const d3 = add(nc6, "d3", "d2d3");
  const b5 = add(d3, "b5", "b7b5");
  const b3 = add(b5, "b3", "b2b3");
  const a6 = add(b3, "a6", "a7a6");
  const nf6 = add(b3, "Nf6", "g8f6");
  const path = [root, e4, e5, nf3, nc6, d3, b5, b3];
  const initial = {
    ...rootView,
    variations: [...edges],
    path: [...path, a6],
    node: a6.node,
    fen: "r1bqkbnr/2pp1ppp/p1n5/1p2p3/4P3/1P1P1N2/P1P2PPP/RNBQKB1R w KQkq - 0 5",
  };
  const d6 = add(b3, "d6", "d7d6");
  const d4 = add(d6, "d4", "d3d4");
  add(d4, "a6", "a7a6");
  const expanded = {
    ...initial,
    revision: "2",
    variations: edges,
    path: [...path, nf6],
    node: nf6.node,
    fen: "r1bqkb1r/p1pp1ppp/2n2n2/1p2p3/4P3/1P1P1N2/P1P2PPP/RNBQKB1R w KQkq - 2 5",
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, initial)))
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, expanded)))
    .mockRejectedValueOnce(new Error("offline"));
  render(<App />);
  const list = await screen.findByRole("region", { name: "Ходы" });
  const rows = () =>
    Array.from(list.querySelectorAll(".variation li"), (li) => li.textContent);
  expect(rows()).toEqual(["3.d3b54.b3a6(4...♘f6)"]);
  await user.click(
    within(list).getByRole("button", { name: "8 · Nf6 · Из PGN" }),
  );
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: { action: { Select: { node: nf6.node } } } },
  });
  expect(rows()).toEqual(["3.d3b54.b3", "4...a6", "4...♘f6", "4...d65.d4a6"]);
  await user.click(
    within(list).getByRole("button", { name: "10 · a6 · Из PGN" }),
  );
  expect(
    within(list).getByRole("button", { current: "step" }).textContent,
  ).toBe("♘f6");
});

test("failed list selection retains the acknowledged current ply without replay", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args)))
    .mockRejectedValueOnce(new Error("lost selection"))
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, rootView, "Conflict")),
    );
  render(<App />);
  const list = await screen.findByRole("region", { name: "Ходы" });
  const next = within(list).getByRole("button", { name: "1 · d4 · Из PGN" });
  await user.click(next);
  await screen.findByRole("alert");
  expect(next.matches(":disabled")).toBe(true);
  expect(
    within(list).getByRole("button", { current: "step" }).textContent,
  ).toBe("Начальная позиция");
  screen.getByText(rootView.fen);
  expect(vi.mocked(invoke).mock.calls).toHaveLength(2);
  await user.click(screen.getByRole("button", { name: "Восстановить доску" }));
  await screen.findByText(/Доска изменилась/);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: null },
  });
  expect(next.matches(":disabled")).toBe(false);
  expect(
    within(list).getByRole("button", { current: "step" }).textContent,
  ).toBe("Начальная позиция");
});

test("coach request in flight does not lock the board", async () => {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
  const user = userEvent.setup();
  try {
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "local_library") {
        const { input } = args as { input: { board?: unknown } };
        return Promise.resolve(
          input.board
            ? reply(args, { ...rootView, revision: "2", black: true })
            : reply(args),
        );
      }
      const { input } = args as { input: { action: unknown } };
      if (input.action === "Cancel") return coachReply(args, "Progress");
      return new Promise(() => undefined);
    });
    render(<App />);
    await act(async () => {
      await Promise.resolve();
    });
    await user.click(screen.getByText("Покажи проверенный вариант"));
    screen.getByText("Отменить запрос");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
      input: { action: "Progress" },
    });
    const move = screen.getByRole("button", { name: "1 · d4 · Из PGN" });
    expect(move.matches(":disabled")).toBe(false);
    await user.click(move);
    screen.getByText(/Чёрные снизу/);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(800);
    });
    expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
      input: { board: { action: { Select: { node: "s:3" } } } },
    });
  } finally {
    vi.useRealTimers();
  }
});

test("library search does not lock the board and a stale library reply does not revert it", async () => {
  const user = userEvent.setup();
  let resolveSearch: (value: unknown) => void = () => {
    throw new Error("Missing search");
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) => Promise.resolve(reply(args)))
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveSearch = resolve;
        }),
    )
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, { ...rootView, revision: "2", black: true })),
    );
  render(<App />);
  await screen.findByRole("region", { name: "Доска партии" });
  await user.click(screen.getByRole("button", { name: "Партии" }));
  await user.click(screen.getByText("Найти"));
  await openAnalysis(user);
  const move = screen.getByRole("button", { name: "1 · d4 · Из PGN" });
  expect(move.matches(":disabled")).toBe(false);
  await user.click(move);
  await screen.findByText(/Чёрные снизу/);
  await act(async () => {
    resolveSearch(reply(vi.mocked(invoke).mock.calls[1][1]));
    await Promise.resolve();
  });
  await screen.findByText(/Чёрные снизу/);
  expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
});

test("a failed first open offers a retry for the same source", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) =>
      Promise.resolve({
        ...reply(args),
        entries: [{ id: "1", white: "Alice", black: "Bob" }],
        board: { revision: "0", notice: "Ready", view: null },
      }),
    )
    .mockRejectedValueOnce(new Error("transport"))
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args)));
  render(<App />);
  await user.click(await screen.findByText("Открыть #1"));
  expect(screen.getByRole("alert").textContent).toMatch(/доск/i);
  await user.click(screen.getByText("Восстановить доску"));
  await screen.findByText(rootView.fen);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: {
      board: { revision: "0", action: { Open: { game: "1", record: null } } },
    },
  });
});

test.each(["1", "3"])(
  "a late account reply at revision %s keeps the newer search page and library revision",
  async (revision) => {
    const user = userEvent.setup();
    let finish = () => {};
    vi.mocked(invoke)
      .mockImplementationOnce((_, args) =>
        Promise.resolve({
          ...reply(args),
          accounts: [],
        }),
      )
      .mockImplementationOnce(
        (_, args) =>
          new Promise((resolve) => {
            finish = () =>
              resolve({
                ...reply(args),
                revision,
                accounts: [],
                offline: true,
                account_result: "Offline",
              });
          }),
      )
      .mockImplementationOnce((_, args) =>
        Promise.resolve({
          ...reply(args),
          accounts: [],
          revision: "3",
          entries: [{ id: "2", white: "Alice", black: "Bob" }],
        }),
      )
      .mockImplementationOnce((_, args) =>
        Promise.resolve(
          reply(args, { ...rootView, revision: "2", black: true }),
        ),
      );
    render(<App />);
    await user.click(screen.getByRole("button", { name: "Партии" }));
    await user.click(
      await screen.findByText("Остановить обновление и выключить сеть"),
    );
    await user.type(screen.getByLabelText("Игрок"), "Alice");
    await user.click(screen.getByText("Найти"));
    await screen.findByText("Alice — Bob");
    await act(async () => {
      finish();
      await Promise.resolve();
    });
    screen.getByText("Alice — Bob");
    await openAnalysis(user);
    await user.click(screen.getByRole("button", { name: "1 · d4 · Из PGN" }));
    await screen.findByText(/Чёрные снизу/);
    screen.getByText("Alice — Bob");
    screen.getByText(/Сеть выключена/);
    expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
      input: { revision: "3", query: { player: "Alice" } },
    });
  },
);

test("a board reply keeps the import report rows", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args)))
    .mockImplementationOnce((_, args) =>
      Promise.resolve({
        ...reply(args),
        rows: [{ ordinal: 1, outcome: "Created", ply: null }],
      }),
    )
    .mockImplementationOnce((_, args) =>
      Promise.resolve(reply(args, { ...rootView, revision: "2", black: true })),
    );
  render(<App />);
  await screen.findByText(rootView.fen);
  await user.click(screen.getByRole("button", { name: "Партии" }));
  await user.type(
    screen.getByPlaceholderText("1. e4 e5 2. Nf3 Nc6 *"),
    "1. e4 *",
  );
  await user.click(screen.getByText("Импортировать"));
  await screen.findByText(/1 — Сохранено/);
  await openAnalysis(user);
  await user.click(screen.getByRole("button", { name: "1 · d4 · Из PGN" }));
  await screen.findByText(/Чёрные снизу/);
  screen.getByText(/1 — Сохранено/);
});

test("account refresh does not lock the board", async () => {
  const user = userEvent.setup();
  const account = {
    id: "1",
    username: "Alice",
    site: "Lichess" as const,
    white: "1",
    black: "0",
    minutes: null,
  };
  const progress = {
    pending: "0",
    nodes: null,
    running: false,
    failed: false,
    syncing: false,
    sync_failed: false,
  };
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) =>
      Promise.resolve({
        ...reply(args),
        accounts: [account],
        offline: false,
        progress,
      }),
    )
    .mockImplementationOnce(() => new Promise(() => undefined))
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(reply(args, { ...rootView, revision: "2", black: true })),
    );
  render(<App />);
  await user.click(screen.getByRole("button", { name: "Партии" }));
  const refresh = await screen.findByRole("button", {
    name: "Обновить партии Lichess · Alice",
  });
  await user.click(refresh);
  await openAnalysis(user);
  const move = screen.getByRole("button", { name: "1 · d4 · Из PGN" });
  expect(move.matches(":disabled")).toBe(false);
  await user.click(move);
  await screen.findByText(/Чёрные снизу/);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: { action: { Select: { node: "s:3" } } } },
  });
});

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
  await user.click(screen.getByRole("button", { name: "1 · d4 · Из PGN" }));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: { action: { Select: { node: "s:3" } } } },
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
  const move = screen.getByRole("button", { name: "1 · d4 · Из PGN" });
  expect(move.matches(":disabled")).toBe(true);
  await user.click(move);
  expect(invoke).toHaveBeenCalledTimes(2);
  await user.click(screen.getByRole("button", { name: "Восстановить доску" }));
  await screen.findByText(/Доска изменилась/);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { board: null },
  });
  screen.getByDisplayValue("e2e5");
  await user.click(screen.getByRole("button", { name: "Сделать пробный ход" }));
  await screen.findByText(/Нелегальный ход/);
  expect(screen.getByLabelText("Текущая FEN").textContent).toBe(rootView.fen);
});

test("an obsolete list selection cannot replace a newer snapshot", async () => {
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
  await user.click(screen.getByRole("button", { name: "1 · d4 · Из PGN" }));
  // A newer read can supersede an in-flight write response.
  await user.click(screen.getByRole("button", { name: "Партии" }));
  await user.click(screen.getByRole("button", { name: "Найти" }));
  await openAnalysis(user);
  await screen.findByText(/Чёрные снизу/);
  await act(() => {
    resolve(
      reply(oldArgs, {
        ...rootView,
        revision: "2",
        node: "s:3",
        parent: rootView.node,
        path: [...rootView.path, rootView.children[1]],
        children: [],
      }),
    );
    return Promise.resolve();
  });
  screen.getByText(/Чёрные снизу/);
  const list = screen.getByRole("region", { name: "Ходы" });
  expect(
    within(list).getByRole("button", { current: "step" }).textContent,
  ).toBe("Начальная позиция");
});
