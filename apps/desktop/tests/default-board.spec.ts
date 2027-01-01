import { expect, test } from "@playwright/test";
import { installDefaultBridge } from "./fixtures/default";

test("the board ships Maple locally with a checkerboard fallback", async ({
  page,
}) => {
  await page.addInitScript(installDefaultBridge);
  await page.goto("/");
  const board = page.locator("cg-board");
  const size = await board.evaluate(async (element) => {
    const background = getComputedStyle(element).backgroundImage;
    const url = background.match(/^url\("(.+?)"\)/)?.[1];
    if (!url || new URL(url).origin !== location.origin)
      throw new Error("Missing local board texture");
    const image = new Image();
    image.src = url;
    await image.decode();
    return [image.naturalWidth, image.naturalHeight];
  });
  expect(size).toEqual([800, 800]);
  await page.route("**/maple-*.jpg", (route) => route.abort());
  const failed = page.waitForEvent("requestfailed", (request) =>
    request.url().includes("/maple-"),
  );
  await page.reload();
  await failed;
  await expect(board).toHaveCSS("background-image", /conic-gradient/);
  await expect(board.locator("piece:visible")).toHaveCount(32);
});

test("the starting board loads all twelve local Merida pieces", async ({
  page,
}) => {
  await page.addInitScript(installDefaultBridge);
  await page.goto("/");
  const pieces = page.locator("cg-board piece:visible");
  await expect(pieces).toHaveCount(32);
  await expect(pieces.first()).toHaveCSS("background-size", "86% 86%");
  await expect(pieces.first()).toHaveCSS("background-position", "50% 50%");
  await expect(pieces.first()).toHaveCSS("background-repeat", "no-repeat");
  const assets = await pieces.evaluateAll(async (nodes) => {
    const roles = {
      pawn: "P",
      knight: "N",
      bishop: "B",
      rook: "R",
      queen: "Q",
      king: "K",
    };
    const urls = new Map<string, string>();
    for (const piece of nodes) {
      const color = piece.classList.contains("white") ? "w" : "b";
      const role = Object.entries(roles).find(([name]) =>
        piece.classList.contains(name),
      );
      const url =
        getComputedStyle(piece).backgroundImage.match(/^url\("(.+)"\)$/)?.[1];
      if (!role || !url || new URL(url).origin !== location.origin)
        throw new Error("Missing local piece");
      urls.set(color + role[1], url);
    }
    return Promise.all(
      Array.from(urls, async ([key, url]) => {
        const image = new Image();
        image.src = url;
        await image.decode();
        return { key, path: new URL(url).pathname };
      }),
    );
  });
  expect(assets).toHaveLength(12);
  for (const { key, path } of assets) expect(path).toContain(`/${key}-`);
});

test("default board mouse, UCI, save, selection and discarded reload at 360 px", async ({
  page,
}) => {
  await page.addInitScript(installDefaultBridge);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  const heading = page.getByRole("region", { name: "Доска партии" });
  const current = page.locator('.move-list [aria-current="step"]');
  const save = page.getByRole("button", {
    name: "Сохранить как партию",
    exact: true,
  });
  await expect(heading).toBeVisible();
  await expect(save).toBeDisabled();
  await expect(page.getByLabel("Оценка позиции")).toHaveText("—");
  await expect(page.locator(".board-column .evaluation")).toHaveCount(0);
  await expect(page.locator(".rail").getByRole("switch")).toBeVisible();
  const surface = page.locator("cg-board");
  const original = await surface.elementHandle();
  const box = await surface.boundingBox();
  if (!box) throw new Error("Missing default board");
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 6.5) / 8 },
  });
  await surface.click({
    position: { x: (box.width * 4.5) / 8, y: (box.height * 4.5) / 8 },
  });
  await expect(current).toContainText("e4");
  await expect(surface.locator(".last-move:visible")).toHaveCount(2);
  expect(await original?.evaluate((el) => el.isConnected)).toBe(true);
  await page.getByRole("region", { name: "Доска партии" }).press("Home");
  const uci = page.getByLabel(/Ход в UCI/);
  await uci.fill("e2e5");
  await uci.press("Enter");
  await expect(page.getByRole("alert")).toContainText("Нелегальный ход");
  await expect(uci).toHaveValue("e2e5");
  await expect(surface.locator(".last-move:visible")).toHaveCount(0);
  await uci.fill("c2c4");
  await uci.press("Enter");
  await expect(current).toContainText("c4");
  await expect(page.locator(".variation [aria-current]")).toContainText("c4");
  await expect(page.locator(".notation")).toContainText("e4");
  expect(await original?.evaluate((el) => el.isConnected)).toBe(true);
  await save.click();
  await expect(page.getByText(/Сохранено в библиотеке/)).toBeVisible();
  await expect(heading).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Перевернуть доску" }),
  ).toHaveCount(0);
  await page.reload();
  await expect(heading).toBeVisible();
  await expect(current).toContainText("Начальная позиция");
  await expect(page.locator(".move-list li")).toHaveCount(1);
  await expect(page.getByText(/Белые снизу/)).toBeVisible();
  await expect(save).toBeDisabled();
  await page.getByRole("button", { name: "Партии", exact: true }).click();
  await page.getByRole("button", { name: "Открыть #1", exact: true }).click();
  await page
    .getByRole("button", { name: "1 · c4 · Из PGN", exact: true })
    .click();
  await page.reload();
  await expect(current).toContainText("c4");
  await page.getByRole("button", { name: "Партии", exact: true }).click();
  await page
    .getByRole("button", { name: "Временная доска", exact: true })
    .click();
  await expect(heading).toBeVisible();
  await expect(current).toContainText("Начальная позиция");
  const overflow = await page
    .locator("main")
    .evaluate((el) => el.scrollWidth > el.clientWidth);
  expect(overflow).toBe(false);
  await page.screenshot({
    path: "test-results/default-board-360.png",
    fullPage: true,
  });
});
