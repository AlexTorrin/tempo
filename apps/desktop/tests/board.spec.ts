import { expect, test } from "@playwright/test";
import { installWorkspaceBridge } from "./fixtures/workspace";

test("five engine continuations stay above history with White scores and a playable board", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  await page.getByText("Открыть #1", { exact: true }).click();
  await page.getByRole("button", { name: "1 · e4 · Из PGN" }).click();
  await page.evaluate(() => {
    const bridge = (
      window as unknown as {
        __TAURI_INTERNALS__: {
          invoke: (
            cmd: string,
            args: {
              input: {
                action: { Select?: unknown; Analyze?: { multipv: number } };
              };
            },
          ) => Promise<unknown>;
        };
      }
    ).__TAURI_INTERNALS__;
    const invoke = bridge.invoke;
    bridge.invoke = (cmd, args) => {
      if (cmd === "get_app_info")
        return Promise.resolve({ version: "1", platform: "linux" });
      if (cmd !== "stockfish") return invoke(cmd, args);
      const { input } = args;
      if (input.action.Select)
        return Promise.resolve({ ...input, result: "Selected" });
      const lines = [
        [
          "e7e5 g1f3 b8c6 f1b5 g8f6 e1g1 f6e4 d2d4",
          "e5 Nf3 Nc6 Bb5 Nf6 O-O Nxe4 d4",
        ],
        ["c7c6 d2d4 d7d5", "c6 d4 d5"],
        ["c7c5 g1f3 d7d6", "c5 Nf3 d6"],
        ["e7e6 d2d4 d7d5", "e6 d4 d5"],
        ["d7d6 d2d4 g8f6", "d6 d4 Nf6"],
      ]
        .slice(0, input.action.Analyze?.multipv)
        .map(([uci, san], i) => ({
          moves: uci.split(" "),
          san: san.split(" "),
          score: { Cp: -20 - i * 10 },
        }));
      return Promise.resolve({
        ...input,
        result: {
          Complete: {
            id: "9",
            white: false,
            name: "Stockfish test",
            depth: 16,
            nodes: "20000",
            cached: false,
            lines,
          },
        },
      });
    };
  });
  const toggle = page.getByRole("switch", { name: "Автооценка" });
  await toggle.click();
  await page.getByText("Выбрать Stockfish").click();
  await page.getByRole("button", { name: "Анализ", exact: true }).click();
  const lines = page.locator(".engine-lines");
  await expect(lines.locator("li")).toHaveCount(5);
  await expect(page.getByLabel("Оценка позиции")).toHaveText("+0.2");
  await expect(lines.locator("li").first()).toContainText("1... e5 2. ♘f3 ♘c6");
  await expect(page.locator(".board-surface svg line")).toHaveCount(5);
  for (const width of [1280, 360]) {
    await page.setViewportSize({ width, height: 800 });
    const box = await lines.boundingBox();
    expect(box!.y + box!.height).toBeLessThanOrEqual(
      (await page.locator(".move-list").boundingBox())!.y,
    );
    expect(
      await page
        .locator("main")
        .evaluate((el) => el.scrollWidth <= el.clientWidth),
    ).toBe(true);
    await page.screenshot({
      path: test.info().outputPath(`lines-${width}.png`),
      fullPage: true,
    });
  }
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await page.getByText("Stockfish и разбор партии").click();
  await page.getByText("Анализировать позицию").click();
  await expect(lines.locator("li")).toHaveCount(1);
  await toggle.click();
  await expect(lines.locator("li")).toHaveCount(5);
});

test("right mouse marks survive panel updates and clear independently from coach arrows", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.goto("/");
  await page.getByText("Открыть #1", { exact: true }).click();
  const surface = page.locator("cg-board");
  await surface.scrollIntoViewIfNeeded();
  const box = await surface.boundingBox();
  if (!box) throw new Error("Missing board");
  const point = (file: number, rank: number) => ({
    x: (box.width * (file - 0.5)) / 8,
    y: (box.height * (8.5 - rank)) / 8,
  });
  const circles = page.locator('.cg-shapes circle[stroke="#15781B"]');
  const arrows = page.locator('.cg-shapes line[stroke="#15781B"]');
  const click = () => surface.click({ button: "right", position: point(4, 4) });
  await click();
  await expect(circles).toHaveCount(1);
  await click();
  await expect(circles).toHaveCount(0);
  await click();
  const start = point(2, 1);
  const end = point(3, 3);
  await page.mouse.move(box.x + start.x, box.y + start.y);
  await page.mouse.down({ button: "right" });
  await page.mouse.move(box.x + end.x, box.y + end.y, { steps: 5 });
  await expect(arrows).toHaveCount(1);
  await page.mouse.up({ button: "right" });
  await expect(circles).toHaveCount(1);
  await page.getByText("Покажи проверенный вариант", { exact: true }).click();
  const coach = page.locator('.cg-shapes line[stroke="#294477"]');
  await expect(coach).toHaveCount(1);
  await expect(arrows).toHaveCount(1);
  await expect(circles).toHaveCount(1);
  await surface.click({ position: point(5, 2) });
  await expect(arrows).toHaveCount(0);
  await expect(circles).toHaveCount(0);
  await expect(coach).toHaveCount(1);
  await surface.click({ position: point(5, 4) });
  await expect(page.locator(".move-list [aria-current]")).toContainText("e4");
  await click();
  await expect(circles).toHaveCount(1);
  await page.getByRole("region", { name: "Доска партии" }).press("Home");
  await expect(circles).toHaveCount(0);
});

test("coach overlay keeps mouse and UCI moves playable at 360 px", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  await page.getByText("Открыть #1", { exact: true }).click();
  const ask = page.getByRole("button", {
    name: "Покажи проверенный вариант",
    exact: true,
  });
  const next = page.getByText("Показать следующий ход", { exact: true });
  const current = page.locator('.move-list [aria-current="step"]');
  const uci = page.getByLabel(/Ход в UCI/);
  await uci.fill("c2c4");
  await ask.click();
  await expect(next).toBeVisible();
  await expect(uci).toHaveValue("c2c4");
  await expect(page.locator("cg-board")).toHaveCount(1);
  await expect(page.locator(".board-surface svg line")).toHaveCount(1);
  await next.press("Escape");
  await expect(ask).toBeFocused();
  await expect(next).toHaveCount(0);
  await ask.click();
  const surface = page.locator("cg-board");
  await surface.scrollIntoViewIfNeeded();
  const box = await surface.boundingBox();
  if (!box) throw new Error("Missing board");
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 6.5) / 8 },
  });
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 4.5) / 8 },
  });
  await expect(current).toContainText("e4");
  await expect(next).toHaveCount(0);
  await page.getByRole("region", { name: "Доска партии" }).press("Home");
  await uci.fill("c2c4");
  await ask.click();
  await uci.press("Enter");
  await expect(current).toContainText("c4");
  await expect(next).toHaveCount(0);
  await page.reload();
  await expect(current).toContainText("c4");
  await expect(next).toHaveCount(0);
});

test("rail restores its split, stacks in order and keeps the opened position across modes", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/");
  await page.evaluate(() => localStorage.setItem("movesHeightPercent", "999"));
  await page.getByText("Открыть #1").click();
  const rail = page.locator(".rail");
  const surface = page.locator(".board-surface");
  const split = rail.getByRole("separator");
  const moves = page.locator(".move-list");
  const coach = page.locator("#mode-coach");
  await expect(page.locator(".workspace.opened")).toHaveCSS(
    "border-width",
    "0px",
  );
  await expect(surface.locator("cg-board")).toHaveCSS("border-radius", "6px");
  await expect(rail).toHaveCSS("border-radius", "8px");
  await expect(rail).toHaveCSS("width", "360px");
  const box = await surface.boundingBox();
  expect(box?.width).toBe(box?.height);
  expect(box!.width).toBeGreaterThanOrEqual(360);
  expect((await rail.boundingBox())!.x).toBeGreaterThan(box!.x + box!.width);
  await expect(split).toHaveAttribute("aria-valuenow", "50");
  await split.press("ArrowDown");
  await expect
    .poll(() =>
      page.evaluate(() => Number(localStorage.getItem("movesHeightPercent"))),
    )
    .toBeGreaterThan(50);
  const saved = await split.getAttribute("aria-valuenow");
  await page.reload();
  await expect(split).toHaveAttribute("aria-valuenow", saved!);
  await moves.getByRole("button", { name: /1 · d4/ }).click();
  await expect(
    page.getByText("Перевернуть доску", { exact: true }),
  ).toHaveCount(0);
  const engine = page.getByRole("button", { name: "Настроить Stockfish" });
  await expect(engine).toBeHidden();
  await page.getByText("Stockfish и разбор партии").click();
  await expect(engine).toBeVisible();
  await expect(
    page.locator("main").evaluate((el) => el.scrollHeight - el.clientHeight),
  ).resolves.toBe(0);
  await expect(coach).toHaveCSS("height", "164px");
  await page.getByRole("button", { name: "Партии", exact: true }).click();
  await expect(surface).toBeHidden();
  await expect(page.locator("#notation")).toBeVisible();
  await expect(engine).toBeHidden();
  await page.getByRole("button", { name: "Анализ", exact: true }).click();
  await expect(engine).toBeVisible();
  await page.getByRole("button", { name: "Тренер", exact: true }).click();
  await expect(engine).toBeHidden();
  await page.getByRole("button", { name: "Анализ", exact: true }).click();
  await expect(page.getByText(/Белые снизу/)).toBeVisible();
  await expect(moves.locator('[aria-current="step"]')).toContainText("d4");
  await page.setViewportSize({ width: 360, height: 800 });
  await expect(page.locator("nav")).toHaveCSS("flex-direction", "row");
  await expect(rail).toHaveCSS("width", "310px");
  const order = [
    surface,
    coach,
    rail.locator(".evaluation"),
    moves,
    page.locator(".move-comment"),
  ];
  const positions = await Promise.all(
    order.map(async (item) => (await item.boundingBox())!.y),
  );
  expect(positions).toEqual([...positions].sort((a, b) => a - b));
  expect(
    await page
      .locator("main")
      .evaluate((main) => main.scrollWidth <= main.clientWidth),
  ).toBe(true);
});

test("compact navigation preserves the loaded review and unfinished move", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/");
  await page.getByText("Открыть #1", { exact: true }).click();
  await page.getByRole("button", { name: "Анализ", exact: true }).click();
  await page.getByText("Stockfish и разбор партии").click();
  await page.getByText("Загрузить сохранённый разбор").click();
  const chart = page.getByRole("group", { name: /Ожидание движка/ });
  const point = chart.getByRole("button", { name: /e2e4.*55%.*43%/ });
  await expect(point).toBeVisible();
  const move = page.getByLabel(/Ход в UCI/);
  await move.fill("e2e");

  for (const [width, direction] of [
    [720, "row"],
    [721, "column"],
  ] as const) {
    await page.setViewportSize({ width, height: 800 });
    await expect(page.locator("nav")).toHaveCSS("flex-direction", direction);
    await expect(point).toBeVisible();
    await expect(move).toHaveValue("e2e");
    await expect(move).toBeFocused();
  }
  await move.press("4");
  await move.press("Enter");
  await expect(page.locator('.move-list [aria-current="step"]')).toContainText(
    "e4",
  );
  await expect(chart).toHaveCount(0);
});

test("keyboard jumps after a chart sample and before a critical move", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  await page.getByText("Открыть #1").press("Enter");
  await page
    .getByRole("button", { name: "Анализ", exact: true })
    .press("Enter");
  const load = page.getByText("Загрузить сохранённый разбор");
  await page.getByText("Stockfish и разбор партии").press("Enter");
  await load.press("Enter");
  const chart = page.getByRole("group", { name: /Ожидание движка/ });
  await expect(chart.locator("circle")).toHaveCount(2);
  await chart.getByRole("button", { name: /e2e4.*55%.*43%/ }).press("Enter");
  const current = page
    .getByRole("region", { name: "Ходы", exact: true })
    .locator('[aria-current="step"]');
  await expect(current).toHaveAccessibleName("1 · e4 · Из PGN");
  await load.press("Enter");
  await page.getByRole("button", { name: /e2e4 · Ошибка/ }).press("Enter");
  await expect(current).toHaveText("Начальная позиция");
});

test("Chessground click, keyboard branch/undo and restart restoration", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  await page.getByRole("button", { name: "Открыть #1", exact: true }).click();
  const board = page.getByRole("region", { name: "Доска партии" });
  const current = board
    .getByRole("region", { name: "Ходы", exact: true })
    .locator('[aria-current="step"]');
  const surface = board.locator("cg-board");
  const box = await surface.boundingBox();
  if (!box) throw new Error("Missing Chessground surface");
  // An illegal drop must return the pawn to e2 without dispatching a move.
  await surface.dragTo(surface, {
    sourcePosition: { x: (box.width * 4.5) / 8, y: (box.height * 6.5) / 8 },
    targetPosition: { x: (box.width * 4.5) / 8, y: (box.height * 3.5) / 8 },
  });
  await expect(board.locator("piece.dragging")).toHaveCount(0);
  await expect(current).toHaveText("Начальная позиция");
  await expect(board.getByRole("alert")).toHaveCount(0);
  // White e2 -> e4 via the real Chessground mouse handler.
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 6.5) / 8 },
  });
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 4.5) / 8 },
  });
  await expect(current).toHaveAccessibleName("1 · e4 · Из PGN");
  await board.focus();
  await page.keyboard.press("ArrowLeft");
  await board
    .getByRole("button", { name: "1 · d4 · Из PGN", exact: true })
    .press("Enter");
  await expect(current).toHaveAccessibleName("1 · d4 · Из PGN");
  await board.focus();
  await page.keyboard.press("Home");
  await board.getByLabel(/Ход в UCI/).fill("e2e5");
  await board
    .getByRole("button", { name: "Сделать пробный ход" })
    .press("Enter");
  await expect(board.getByRole("alert")).toContainText("Нелегальный ход");
  await board.getByLabel(/Ход в UCI/).fill("c2c4");
  await board
    .getByRole("button", { name: "Сделать пробный ход" })
    .press("Enter");
  await expect(current).toHaveAccessibleName("1 · c4 · Гипотеза");
  await expect(board.getByText(/Белые снизу/)).toBeVisible();
  await page.reload();
  await expect(current).toHaveAccessibleName("1 · c4 · Гипотеза");
  await expect(board.getByText(/Белые снизу/)).toBeVisible();
  await expect(board.getByLabel("Текущая FEN")).toContainText("2P5");
  await expect(
    board.getByText("<script>untrusted comment</script>"),
  ).toBeVisible();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await page.screenshot({
    path: test.info().outputPath("restored-board.png"),
    fullPage: true,
  });
});

test("mouse promotion waits for an explicit underpromotion choice", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.goto("/");
  await page.getByRole("button", { name: "Открыть #2", exact: true }).click();
  const board = page.getByRole("region", { name: "Доска партии" });
  const surface = board.locator("cg-board");
  const box = await surface.boundingBox();
  if (!box) throw new Error("Missing board");
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 1.5) / 8 },
  });
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 0.5) / 8 },
  });
  await expect(
    board.getByRole("group", { name: /Выберите превращение/ }),
  ).toBeVisible();
  await expect(board.getByLabel("Текущая FEN")).toContainText("7k/4P3");
  await board.getByRole("button", { name: "e7e8n", exact: true }).click();
  await expect(board.getByLabel("Текущая FEN")).toContainText("4N2k");
});
