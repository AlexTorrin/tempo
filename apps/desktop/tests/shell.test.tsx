import { act, cleanup, render, screen } from "@testing-library/react";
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
      entries: [],
      next: null,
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

test("restore requires a fresh confirmation after cancel or failure", async () => {
  const user = userEvent.setup();
  const name = `1700000000000-${"a".repeat(64)}.sqlite3`;
  const actions: unknown[] = [];
  vi.mocked(invoke).mockImplementation((command, args) => {
    if (command === "get_app_info")
      return Promise.resolve({ version: "1", platform: "linux" });
    const { input } = args as { input: { action: unknown } };
    actions.push(input.action);
    const list = input.action === "ListBackups";
    return Promise.resolve({
      ...input,
      games: "0",
      studies: "0",
      entries: [],
      rows: [],
      next: null,
      revision: "4",
      board: { revision: "9", notice: "Ready", view: null },
      backups: list ? [name] : [],
      notice: !input.action || list ? "Ready" : "RestoreFailed",
    });
  });
  render(<App />);
  await screen.findByText("Пока нет партий");
  async function press(label: string) {
    (await screen.findByRole("button", { name: label })).focus();
    await user.keyboard("{Enter}");
  }
  await press("Настройки");
  await press("Показать все копии");
  await press("Восстановить из копии");
  await press("Отмена");
  expect(actions).toEqual([null, "ListBackups"]);
  await press("Восстановить из копии");
  await press("Заменить библиотеку");
  await screen.findByText(/Не удалось восстановить библиотеку/);
  expect(actions.at(-1)).toEqual({ Restore: { name, board: "9" } });
  await press("Показать все копии");
  expect(screen.queryByText("Заменить библиотеку")).toBeNull();
  expect(actions).toHaveLength(4);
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
  const field = screen.getByLabelText(/Введите ходы/);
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

function libraryResponse(
  args: unknown,
  entries = [savedEntry],
  next: string | null = null,
) {
  const { input } = args as { input: object };
  return {
    ...input,
    games: "2",
    studies: "0",
    notice: "Ready",
    rows: [],
    entries,
    next,
  };
}

const savedEntry = {
  id: "30",
  white: "<script>Анна</script>",
  black: "Bob",
  date: "2026.01.01",
  result: "1-0",
  study: false,
  ambiguous: true,
};

test("library search filters and page cursors use IPC, and hostile tags stay text", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockImplementation((_command, args) =>
    Promise.resolve(libraryResponse(args, [savedEntry], "5")),
  );
  render(<App />);
  await screen.findByText("<script>Анна</script> — Bob");
  expect(document.querySelector("script")).toBeNull();
  screen.getByText("Возможный дубликат · сохранено отдельно");
  await user.type(screen.getByLabelText("Игрок"), "АННА");
  await user.selectOptions(screen.getByLabelText("Тип записи"), "Games");
  await user.selectOptions(screen.getByLabelText("Результат"), "1-0");
  screen.getByRole("button", { name: "Найти" }).focus();
  await user.keyboard("{Enter}");
  expect(vi.mocked(invoke).mock.lastCall).toMatchObject([
    "local_library",
    {
      input: {
        source: null,
        query: { player: "АННА", kind: "Games", result: "1-0", before: null },
      },
    },
  ]);
  await user.click(
    await screen.findByRole("button", { name: "Следующая страница" }),
  );
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { query: { before: "5", player: "АННА" } },
  });
  await user.click(screen.getByRole("button", { name: "В начало" }));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: { query: { before: null } },
  });
  await user.click(screen.getByRole("button", { name: "Следующая страница" }));
  await user.type(screen.getByLabelText(/Вставьте одну/), "e4 *");
  await user.click(screen.getByRole("button", { name: "Импортировать" }));
  expect(vi.mocked(invoke).mock.lastCall?.[1]).toMatchObject({
    input: {
      source: { kind: "Pgn", raw: "e4 *" },
      query: { before: null, player: "АННА" },
    },
  });
});

test("search failure hides old rows, preserves the import draft and retries from keyboard", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(libraryResponse(args)),
    )
    .mockRejectedValueOnce(new Error("database unavailable"))
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(libraryResponse(args, [])),
    );
  render(<App />);
  await screen.findByText("<script>Анна</script> — Bob");
  await user.type(screen.getByLabelText(/Вставьте одну/), "e4 e5");
  await user.type(screen.getByLabelText("Игрок"), "Nobody");
  await user.click(screen.getByRole("button", { name: "Найти" }));
  await screen.findByRole("alert");
  expect(screen.queryByText("<script>Анна</script> — Bob")).toBeNull();
  screen.getByDisplayValue("e4 e5");
  screen.getByDisplayValue("Nobody");
  await user.type(screen.getByLabelText(/Вставьте одну/), " Nf3");
  screen.getByRole("alert");
  expect(screen.queryByText("<script>Анна</script> — Bob")).toBeNull();
  screen.getByRole("button", { name: "Повторить поиск" }).focus();
  await user.keyboard("{Enter}");
  await screen.findByText("Подходящих записей нет.");
  expect(screen.queryByRole("alert")).toBeNull();
  screen.getByDisplayValue("e4 e5 Nf3");
});

test("a late matched search response cannot replace the newer query", async () => {
  const user = userEvent.setup();
  let resolveOld: (value: unknown) => void = () => {
    throw new Error("No pending search");
  };
  let oldArgs: unknown;
  vi.mocked(invoke)
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(libraryResponse(args)),
    )
    .mockImplementationOnce((_command, args) => {
      oldArgs = args;
      return new Promise((resolve) => {
        resolveOld = resolve;
      });
    })
    .mockImplementationOnce((_command, args) =>
      Promise.resolve(libraryResponse(args, [])),
    );
  render(<App />);
  await screen.findByText("<script>Анна</script> — Bob");
  await user.type(screen.getByLabelText("Игрок"), "Old");
  await user.click(screen.getByRole("button", { name: "Найти" }));
  await screen.findByText("Загрузка…");
  await user.clear(screen.getByLabelText("Игрок"));
  await user.type(screen.getByLabelText("Игрок"), "New");
  await user.click(screen.getByRole("button", { name: "Найти" }));
  await screen.findByText("Подходящих записей нет.");
  await act(() => {
    resolveOld(libraryResponse(oldArgs));
    return Promise.resolve();
  });
  screen.getByText("Подходящих записей нет.");
  expect(screen.queryByText("<script>Анна</script> — Bob")).toBeNull();
  screen.getByDisplayValue("New");
});

test("offline schedule and automatic review controls keep the queue visible on failure", async () => {
  const user = userEvent.setup();
  function respond(
    minutes: number | null,
    nodes: number | null,
    account_result: string | null,
  ) {
    vi.mocked(invoke).mockImplementationOnce((_command, args) => {
      const { input } = args as { input: object };
      return Promise.resolve({
        ...input,
        accounts: [
          {
            site: "Lichess",
            username: "Alice",
            white: "1",
            black: "0",
            minutes,
          },
        ],
        offline: true,
        account_result,
        progress: {
          pending: "1",
          nodes,
          running: !!nodes,
          failed: false,
          syncing: false,
          sync_failed: false,
        },
        games: "1",
        studies: "0",
        notice: "Ready",
        rows: [],
        entries: [],
        next: null,
      });
    });
  }
  respond(null, null, null);
  render(<App />);
  const schedule = await screen.findByLabelText(/Автообновление .*Alice/);
  respond(15, null, "Scheduled");
  await user.selectOptions(schedule, "15");
  expect(vi.mocked(invoke).mock.calls.at(-1)?.[1]).toMatchObject({
    input: {
      action: {
        Accounts: {
          Schedule: { site: "Lichess", username: "Alice", minutes: 15 },
        },
      },
    },
  });
  await screen.findByText("Расписание сохранено.");
  respond(15, null, "SelectEngine");
  await user.click(screen.getByText("Включить авторазбор"));
  await screen.findByText(/Сначала откройте партию/);
  screen.getByText(/Партий в очереди .*: 1/);
  respond(15, 20000, "QuickStarted");
  await user.click(screen.getByText("Включить авторазбор"));
  await screen.findByText(/Идёт разбор партии/);
  respond(15, null, "QuickPaused");
  await user.click(screen.getByText("Приостановить авторазбор"));
  await screen.findByText("Включить авторазбор");
  expect(vi.mocked(invoke).mock.calls.at(-1)?.[1]).toMatchObject({
    input: { action: { Accounts: "PauseQuick" } },
  });
});

test("progress retries without replacing drafts or undoing pause with a late read", async () => {
  const user = userEvent.setup();
  const reply = (args: unknown, nodes: number | null) => ({
    ...libraryResponse(args),
    accounts: [],
    offline: true,
    progress: {
      pending: "1",
      nodes,
      running: false,
      failed: false,
      syncing: false,
      sync_failed: false,
    },
  });
  let late = () => {};
  vi.mocked(invoke)
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, 20000)))
    .mockRejectedValueOnce(new Error("storage"))
    .mockImplementationOnce(
      (_, args) =>
        new Promise((resolve) => {
          late = () => resolve(reply(args, 20000));
        }),
    )
    .mockImplementationOnce((_, args) => Promise.resolve(reply(args, null)));
  vi.useFakeTimers();
  try {
    await act(async () => {
      render(<App />);
      await Promise.resolve();
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    screen.getByText(/Прогресс недоступен/);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
  } finally {
    vi.useRealTimers();
  }
  await user.type(screen.getByLabelText("Публичное имя игрока"), "Alice");
  await user.click(screen.getByText("Приостановить авторазбор"));
  await act(async () => {
    late();
    await Promise.resolve();
  });
  screen.getByText("Включить авторазбор");
  screen.getByDisplayValue("Alice");
  expect(screen.queryByText(/Прогресс недоступен/)).toBeNull();
});

test("manual refresh retries, reports partial progress and ignores late replies after going offline", async () => {
  const user = userEvent.setup();
  const account = {
    site: "ChessCom",
    username: "Alice",
    white: "1",
    black: "0",
  };
  function respond(
    offline: boolean,
    account_result: unknown,
    accounts = [account],
  ) {
    vi.mocked(invoke).mockImplementationOnce((_command, args) => {
      const { input } = args as { input: object };
      return Promise.resolve({
        ...input,
        accounts,
        offline,
        account_result,
        games: "1",
        studies: "0",
        notice: "Ready",
        rows: [],
        entries: [],
        next: null,
      });
    });
  }
  respond(true, null, []);
  render(<App />);
  await user.selectOptions(
    await screen.findByLabelText("Платформа"),
    "ChessCom",
  );
  respond(true, "Connected");
  await user.type(
    screen.getByLabelText("Публичное имя игрока"),
    "Alice{Enter}",
  );
  expect(vi.mocked(invoke).mock.calls.at(-1)).toMatchObject([
    "local_library",
    {
      input: {
        action: {
          Accounts: {
            Configure: { site: "ChessCom", username: "Alice", connected: true },
          },
        },
      },
    },
  ]);
  const refresh = await screen.findByRole("button", {
    name: "Обновить партии Chess.com · Alice",
  });
  expect(refresh.matches(":disabled")).toBe(true);
  respond(false, "Online");
  await user.click(screen.getByText(/Включить сеть/));
  respond(false, "NetworkFailure");
  await user.click(refresh);
  await screen.findByText(/Проверьте подключение/);
  respond(false, { Refreshed: { processed: 1, skipped: 2, more: true } });
  await user.click(refresh);
  await screen.findByText(
    /с учётом повторов: 1 · Пропущено: 2.*Есть ещё партии/,
  );
  let finish = () => {};
  vi.mocked(invoke).mockImplementationOnce(
    (_command, args) =>
      new Promise((resolve) => {
        const { input } = args as { input: object };
        finish = () =>
          resolve({
            ...input,
            games: "99",
            studies: "0",
            accounts: [],
            entries: [],
            offline: false,
          });
      }),
  );
  await user.click(refresh);
  await screen.findByText(/Обновляем партии игрока Alice/);
  respond(true, "Offline");
  await user.click(screen.getByText(/Остановить обновление/));
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  await screen.findByText(/Сеть выключена. Сохранённые партии доступны/);
  expect(refresh.matches(":disabled")).toBe(true);
  screen.getByText("Белые: 1 · Чёрные: 0");
});

function modelBridge() {
  const actions: unknown[] = [];
  const base = {
    local: [null, null],
    cloud: [null, null],
    remaining: null,
    models: [],
    status: "Ready",
    revision: "1",
    attempts: 0,
    background: false,
  };
  vi.mocked(invoke).mockImplementation((command, args) => {
    if (command === "get_app_info")
      return Promise.resolve({ version: "1", platform: "linux" });
    const { input } = args as {
      input: { request: string; session: string; action: unknown };
    };
    const envelope = {
      ...base,
      session: input.session,
      request: input.request,
    };
    if (command === "local_library")
      return Promise.resolve({
        ...envelope,
        offline: false,
        entries: [],
        rows: [],
        games: "0",
        studies: "0",
        notice: "Ready",
      });
    actions.push(input.action);
    return Promise.resolve(envelope);
  });
  return actions;
}

test("model discovery recovers, treats IDs as text and probes only the chosen local task", async () => {
  const user = userEvent.setup();
  const actions = modelBridge();
  render(<App />);
  await screen.findByText("Пока нет партий");
  await user.click(screen.getByText("Настройки"));
  await user.click(screen.getByText("Настройки моделей"));
  const discover = await screen.findByText("Получить список моделей");
  vi.mocked(invoke).mockRejectedValueOnce(new Error("private"));
  await user.click(discover);
  await screen.findByRole("alert");
  expect(screen.queryByText("private")).toBeNull();
  await user.click(screen.getByText("Повторить"));
  const id = "<img src=x>";
  vi.mocked(invoke).mockImplementationOnce((_, args) =>
    Promise.resolve({
      ...(args as { input: object }).input,
      status: "Found",
      models: [id],
      local: [null, null],
      remaining: null,
      revision: "2",
    }),
  );
  await user.click(await screen.findByText("Получить список моделей"));
  await user.selectOptions(await screen.findByRole("combobox"), id);
  expect(document.querySelector("img")).toBeNull();
  await user.click(screen.getByRole("radio", { name: "Сводка" }));
  await user.click(screen.getByText("Проверить и выбрать"));
  expect(actions.at(-1)).toEqual({
    Probe: { address: "127.0.0.1:1234", model: id, limit: 256, summary: true },
  });
});

test("funding and preview do not submit a paid request; stop wins over a late result", async () => {
  const user = userEvent.setup();
  const actions = modelBridge();
  render(<App />);
  await screen.findByText("Пока нет партий");
  await user.click(screen.getByText("Настройки"));
  await user.click(screen.getByText("Настройки моделей"));
  const key = await screen.findByLabelText(/Ключ API/);
  await user.type(key, "test-secret");
  await user.type(screen.getByLabelText(/Лимит сеанса/), "1");
  await user.type(screen.getAllByLabelText("ID модели")[0], "cloud");
  for (const field of [
    "Тариф за ввод",
    "Тариф за вывод",
    "Полное окно контекста",
  ])
    await user.type(screen.getAllByLabelText(field)[0], "100");
  const cloud = {
    cloud: ["cloud", null],
    local: [null, null],
    remaining: "10000000",
    revision: "2",
    background: false,
  };
  const respond = (extra: object) =>
    vi.mocked(invoke).mockImplementationOnce((_, args) => {
      const { session, request, action } = (
        args as { input: { session: string; request: string; action: unknown } }
      ).input;
      actions.push(action);
      return Promise.resolve({ ...cloud, session, request, ...extra });
    });
  respond({ status: "Funded" });
  await user.click(screen.getByText("Включить OpenAI с новым лимитом"));
  expect((key as HTMLInputElement).value).toBe("");
  expect(actions.at(-1)).toMatchObject({
    Fund: { key: "test-secret", cents: 1, save: false, summary: null },
  });
  respond({
    status: "Ready",
    preview: { body: '{"model":"cloud"}', maximum: "8448" },
  });
  await user.click(await screen.findByText(/Показать тестовый запрос/));
  await screen.findByText(/Максимальный резерв: \$0.000008448/);
  expect(actions).not.toContain("Approve");
  let finish = () => {};
  vi.mocked(invoke).mockImplementationOnce(
    (_, args) =>
      new Promise((resolve) => {
        const { input } = args as { input: { action: unknown } };
        actions.push(input.action);
        finish = () => resolve({ ...input, ...cloud, status: "Tested" });
      }),
  );
  await user.click(screen.getByText("Подтвердить одну платную проверку"));
  expect(actions.at(-1)).toBe("Approve");
  respond({ status: "Stopped", remaining: null });
  await user.click(screen.getByText(/Остановить проверки/));
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  await screen.findByText(/Остановлено. Ключ сеанса удалён/);
  expect(screen.queryByText(/Проверка пройдена/)).toBeNull();
});
