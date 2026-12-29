import { test, expect } from "@playwright/test";

test("selected PGN retains bytes, retries safely and shows partial diagnostics", async ({
  page,
}) => {
  await page.addInitScript(() => {
    let attempts = 0;
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      value: {
        invoke(
          command: string,
          {
            input,
          }: {
            input: {
              source: { raw: string; label: string } | null;
              revision: string;
            };
          },
        ) {
          const reply = {
            ...input,
            games: "0",
            studies: "0",
            rows: [],
            notice: "Ready",
          };
          if (command !== "local_library")
            throw new Error("Unexpected command");
          if (!input.source) return Promise.resolve(reply);
          if (
            input.source.raw !==
              "\ufeff1.e4 {<script>bad</script>} *\r\n\r\n1.e5 *" ||
            input.source.label !== "games.pgn"
          )
            throw new Error("Source changed");
          attempts++;
          if (attempts === 1) return Promise.reject(new Error("unavailable"));
          if (attempts === 2)
            return Promise.resolve({
              ...reply,
              notice: "Conflict",
              revision: "2",
              games: "1",
            });
          if (input.revision !== "2") throw new Error("Stale revision");
          return Promise.resolve({
            ...reply,
            games: "2",
            revision: "3",
            rows: [
              { ordinal: 1, outcome: "Created", ply: null },
              { ordinal: 2, outcome: "Move", ply: 1 },
            ],
          });
        },
      },
    });
  });
  await page.setViewportSize({ width: 360, height: 640 });
  await page.goto("/");
  const file = page.locator("input[type=file]");
  await file.setInputFiles({
    name: "broken.pgn",
    mimeType: "text/plain",
    buffer: Buffer.from([255]),
  });
  await expect(page.getByRole("alert")).toContainText("UTF-8");
  await file.setInputFiles({
    name: "games.pgn",
    mimeType: "text/plain",
    buffer: Buffer.from("\ufeff1.e4 {<script>bad</script>} *\r\n\r\n1.e5 *"),
  });
  await expect(page.getByText("games.pgn")).toBeVisible();
  const submit = page.getByRole("button", { name: "Импортировать" });
  await submit.press("Enter");
  await page.getByRole("button", { name: "Повторить" }).press("Enter");
  await expect(page.getByRole("alert")).toContainText("изменилась");
  await submit.press("Enter");
  await expect(page.getByText("Запись 1 — Сохранено")).toBeVisible();
  await expect(page.getByText(/Запись 2 · полуход 1/)).toBeVisible();
  await expect(page.getByText("Партий: 2 · Этюдов: 0")).toBeVisible();
  await expect(page.getByText("bad")).toHaveCount(0);
});

test("keyboard resize, theme and retry across a failed bridge call", async ({
  page,
}) => {
  await page.addInitScript(() => {
    let attempts = 0;
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      value: {
        invoke(command: string, args?: { input: object }) {
          if (command === "local_library")
            return Promise.resolve({
              ...args?.input,
              games: "0",
              studies: "0",
              notice: "Ready",
              rows: [],
            });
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
