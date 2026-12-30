import { expect, test } from "@playwright/test";
import { installWorkspaceBridge } from "./fixtures/workspace";

test("keyboard jumps after a chart sample and before a critical move", async ({
  page,
}) => {
  await page.addInitScript(installWorkspaceBridge);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  await page.getByText("Открыть #1").press("Enter");
  const load = page.getByText("Загрузить сохранённый разбор");
  await load.press("Enter");
  const chart = page.getByRole("group", { name: /Ожидание движка/ });
  await expect(chart.locator("circle")).toHaveCount(2);
  await chart.getByRole("button", { name: /e2e4.*55%.*43%/ }).press("Enter");
  const current = page
    .getByRole("region", { name: "Ходы", exact: true })
    .locator('[aria-current="step"]');
  await expect(current).toHaveText("1 · e4 · Из PGN");
  await load.press("Enter");
  await page.getByRole("button", { name: /e2e4 · Ошибка/ }).press("Enter");
  await expect(current).toHaveText("Начальная позиция");
});

test("Chessground click, keyboard branch/undo, flip and restart restoration", async ({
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
  await expect(current).toHaveText("1 · e4 · Из PGN");
  await board.focus();
  await page.keyboard.press("ArrowLeft");
  await board
    .getByRole("button", { name: "1 · d4 · Из PGN", exact: true })
    .press("Enter");
  await expect(current).toHaveText("1 · d4 · Из PGN");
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
  await expect(current).toHaveText("1 · c4 · Гипотеза");
  await board.getByRole("button", { name: "Перевернуть доску" }).click();
  await expect(board.getByText(/Чёрные снизу/)).toBeVisible();
  await page.reload();
  await expect(current).toHaveText("1 · c4 · Гипотеза");
  await expect(board.getByText(/Чёрные снизу/)).toBeVisible();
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
