import { test, expect } from "@playwright/test";

test("keyboard resize, theme and retry across a failed bridge call", async ({
  page,
}) => {
  await page.addInitScript(() => {
    let attempts = 0;
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      value: {
        invoke(command: string) {
          if (command !== "get_app_info" || ++attempts === 1)
            return Promise.reject(new Error("Transport unavailable"));
          return Promise.resolve({ version: "9.8.7", platform: "linux" });
        },
      },
    });
  });
  await page.goto("/");
  await expect(page.getByText("Пока нет партий")).toBeVisible();
  const divider = page.getByRole("separator");
  const left = () => divider.evaluate((el) => el.getBoundingClientRect().x);
  const initial = await left();
  await divider.press("ArrowRight");
  await expect.poll(left).toBeGreaterThan(initial);
  // ResizeObserver delivers the persisted width after layout.
  await expect
    .poll(() =>
      page.evaluate(() => Number(localStorage.getItem("navigationWidth"))),
    )
    .toBeGreaterThan(initial);
  await page.reload();
  await expect.poll(left).toBeGreaterThan(initial);
  await page.getByRole("button", { name: "Тёмная тема" }).click();
  await expect(
    page.getByRole("button", { name: "Светлая тема" }),
  ).toBeVisible();
  await page.setViewportSize({ width: 390, height: 640 });
  await expect(divider).toHaveCount(0);
  await page.getByRole("button", { name: "Настройки" }).press("Enter");
  await expect(page.getByRole("alert")).toBeVisible();
  await page.getByRole("button", { name: "Повторить" }).press("Enter");
  await expect(page.getByText("9.8.7")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
});
