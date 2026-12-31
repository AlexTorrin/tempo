import { expect, test } from "@playwright/test";
import { installDefaultBridge } from "./fixtures/default";

test("default board mouse, UCI, save, selection and discarded reload at 360 px", async ({
  page,
}) => {
  await page.addInitScript(installDefaultBridge);
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  const heading = page.getByRole("heading", { name: "Временная доска" });
  const current = page.locator('.move-list [aria-current="step"]');
  const save = page.getByRole("button", {
    name: "Сохранить как партию",
    exact: true,
  });
  await expect(heading).toBeVisible();
  await expect(save).toBeDisabled();
  await expect(page.getByLabel("Оценка позиции")).toHaveText(
    "Нет оценки движка",
  );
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
  await page.getByRole("button", { name: "Перевернуть доску" }).click();
  await page.reload();
  await expect(heading).toBeVisible();
  await expect(current).toContainText("Начальная позиция");
  await expect(page.locator(".move-list li")).toHaveCount(1);
  await expect(page.getByText(/Чёрные снизу/)).toBeVisible();
  await expect(save).toBeDisabled();
  await page.getByRole("button", { name: "Открыть #1", exact: true }).click();
  await page
    .getByRole("button", { name: "1 · c4 · Из PGN", exact: true })
    .click();
  await page.reload();
  await expect(current).toContainText("c4");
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
