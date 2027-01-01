import { test, expect } from "@playwright/test";

test("narrow library supports keyboard filters and bounded page navigation", async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      value: {
        invoke(
          command: string,
          {
            input,
          }: {
            input: {
              query: {
                collection: string | null;
                player: string;
                kind: string;
                result: string | null;
                before: string | null;
              };
            };
          },
        ) {
          if (command !== "local_library")
            throw new Error("Unexpected command");
          const query = input.query;
          const matches =
            !query.player ||
            (query.player === "АННА" &&
              query.collection === "Training" &&
              query.kind === "Games" &&
              query.result === "1-0");
          const entry = {
            collections: ["Training"],
            id: query.before ? "1" : "30",
            white: query.before ? "Earlier" : "<script>Анна</script>",
            black: "Bob",
            date: "2026.01.01",
            result: "1-0",
            study: false,
            ambiguous: false,
          };
          return Promise.resolve({
            ...input,
            games: "30",
            studies: "0",
            notice: "Ready",
            revision: "30",
            collections: ["Training"],
            rows: [],
            entries: matches ? [entry] : [],
            next: matches && !query.before ? "5" : null,
          });
        },
      },
    });
  });
  await page.setViewportSize({ width: 360, height: 640 });
  await page.goto("/");
  await expect(page.getByText("<script>Анна</script> — Bob")).toBeVisible();
  await page.getByLabel("Игрок", { exact: true }).fill("АННА");
  await page.getByLabel("Тип записи").selectOption("Games");
  await page.getByLabel("Коллекция", { exact: true }).selectOption("Training");
  await page.getByLabel("Результат", { exact: true }).selectOption("1-0");
  await page.getByRole("button", { name: "Найти", exact: true }).press("Enter");
  await expect(page.getByText("<script>Анна</script> — Bob")).toBeVisible();
  await page.getByRole("button", { name: "Следующая страница" }).press("Enter");
  await expect(page.getByText("Earlier — Bob")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Следующая страница" }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "В начало" }).press("Enter");
  await expect(page.getByText("<script>Анна</script> — Bob")).toBeVisible();
  await page.getByLabel("Игрок", { exact: true }).fill("Nobody");
  await page.getByRole("button", { name: "Найти", exact: true }).press("Enter");
  await expect(page.getByText("Подходящих записей нет.")).toBeVisible();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
});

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
            entries: [],
            next: null,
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
  await page
    .getByRole("button", { name: "Повторить", exact: true })
    .press("Enter");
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
              entries: [],
              next: null,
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
  await expect(page.getByRole("button", { name: "Тёмная тема" })).toHaveCount(
    0,
  );
  await page.getByRole("button", { name: "Настройки" }).press("Enter");
  await page.getByRole("button", { name: "Тёмная тема" }).click();
  await expect(
    page.getByRole("button", { name: "Светлая тема" }),
  ).toBeVisible();
  await page.setViewportSize({ width: 390, height: 640 });
  await expect(divider).toHaveCount(0);
  await expect(page.getByRole("alert")).toBeVisible();
  await page.getByRole("button", { name: "Повторить" }).press("Enter");
  await expect(page.getByText("9.8.7")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
});
