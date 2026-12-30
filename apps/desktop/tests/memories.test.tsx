import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { Memories } from "../src/pages/settings/Memories";
import type { MemoryAction, MemoryReply, MemoryScope } from "../src/shared/ipc";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

type Input = {
  request: string;
  session: string;
  revision: string;
  scope: MemoryScope;
  phrase: string | null;
  offset: number;
  action: MemoryAction;
};
const record: MemoryReply["entries"][number] = {
  id: "13",
  source: { game: "1", record: "2", node: "s:3" },
  text: "Замечать вилки",
  origin: { Pattern: { sample: 5, exceptions: 2, confidence: 60 } },
  stale: true,
  reviewed: "1700000000",
};
function setup() {
  const user = userEvent.setup();
  const refresh = vi.fn();
  const calls: Input[] = [];
  const responses: Partial<MemoryReply>[] = [];
  vi.mocked(invoke).mockImplementation((cmd, args) => {
    expect(cmd).toBe("memory_settings");
    const { input } = args as { input: Input };
    calls.push(input);
    return Promise.resolve({
      request: input.request,
      session: input.session,
      revision: "4",
      conflict: false,
      more: false,
      entries: [record],
      style: { preset: "Socratic", prompt: "" },
      exported: null,
      ...responses.shift(),
    } satisfies MemoryReply);
  });
  render(<Memories view={null} refresh={refresh} />);
  const press = async (name: string) =>
    user.click(await screen.findByRole("button", { name }));
  return { user, calls, responses, press, refresh };
}

test("inspect provenance, export one note, correct and explicitly forget", async () => {
  const { user, calls, responses, press, refresh } = setup();
  await press("Открыть память и стиль");
  await screen.findByText(/Вывод на основе партий.*60%/);
  screen.getByText(/Пора перепроверить/);
  screen.getByText(/s:3/);
  responses.push({ exported: "exports/13.json" });
  await press("Экспорт в JSON");
  await screen.findByText("Заметка сохранена в JSON · exports/13.json");
  expect(calls.at(-1)).toMatchObject({
    revision: "4",
    action: { Export: "13" },
  });
  expect(refresh).not.toHaveBeenCalled();
  await press("Исправить заметку");
  const field = screen.getByLabelText("Исправить заметку");
  await user.clear(field);
  await user.type(field, "Проверить шахи");
  responses.push({
    revision: "5",
    entries: [
      { ...record, text: "Проверить шахи", origin: "Player", stale: false },
    ],
  });
  await press("Сохранить исправление");
  await screen.findByText(/Слова игрока/);
  expect(calls.at(-1)?.action).toEqual({
    Correct: { id: "13", text: "Проверить шахи" },
  });
  await press("Забыть");
  await press("Отмена");
  expect(calls).toHaveLength(3);
  await press("Забыть");
  responses.push({ revision: "6", entries: [] });
  await press("Удалить заметку и зависимые сводки");
  await screen.findByText("Заметок не найдено.");
  expect(calls.at(-1)).toMatchObject({
    revision: "5",
    action: { Forget: "13" },
  });
  expect(refresh).toHaveBeenCalledTimes(2);
});

test("persona preview only displays text and reset persists through IPC", async () => {
  const { user, calls, responses, press } = setup();
  await press("Открыть память и стиль");
  const tone = screen.getByLabelText("Тон общения");
  await user.selectOptions(tone, "Friendly");
  screen.getByText(/Не спешите/);
  await user.selectOptions(tone, "Adaptive");
  screen.getByText(/Начните с одного изменения/);
  await user.selectOptions(tone, "Strict");
  await screen.findByText(/Назовите угрозу/);
  const hostile = "<img src=x> board.open +9";
  await user.type(screen.getByLabelText("Личные пожелания к стилю"), hostile);
  screen.getByText(hostile, { selector: "bdi" });
  expect(screen.queryByRole("img")).toBeNull();
  expect(calls).toHaveLength(1);
  const style = { preset: "Strict", prompt: hostile } as const;
  responses.push({ revision: "5", style });
  await press("Сохранить стиль");
  expect(calls.at(-1)?.action).toEqual({ SetStyle: style });
  await screen.findByText(/Стиль тренера · Строгий/);
  responses.push({ revision: "6" });
  await press("Вернуть сократический стиль");
  expect(calls.at(-1)).toMatchObject({ revision: "5", action: "Reset" });
  expect(screen.queryByText(hostile)).toBeNull();
  await screen.findByText(/Стиль тренера · Сократический/);
  await user.selectOptions(screen.getByLabelText("Тон общения"), "Friendly");
  responses.push({ revision: "7" });
  await press("Вернуть сократический стиль");
  await screen.findByText(/Что изменилось\? Какой ответ/);
});

test("stale writes and mismatched responses require a read before retry", async () => {
  const { calls, responses, press } = setup();
  responses.push({ session: "other" });
  await press("Открыть память и стиль");
  await screen.findByText(/Не удалось подтвердить/);
  expect(screen.queryByText(record.text)).toBeNull();
  await press("Обновить память");
  await press("Забыть");
  responses.push({ conflict: true, revision: "5" });
  await press("Удалить заметку и зависимые сводки");
  await screen.findByText(/Библиотека изменилась/);
  await press("Удалить заметку и зависимые сводки");
  expect(calls).toHaveLength(3);
  responses.push({ revision: "5", entries: [] });
  await press("Обновить память");
  await screen.findByText("Заметок не найдено.");
  expect(calls.at(-1)?.action).toBe("Read");
});

test("filter, page, switch scope and prevent attaching notes without a source", async () => {
  const { calls, responses, press, user } = setup();
  await press("Открыть память и стиль");
  await user.type(screen.getByLabelText("Точная фраза"), "вилки");
  responses.push({ more: true });
  await press("Найти заметки");
  await press("Ещё заметки");
  expect(calls.at(-1)).toMatchObject({ phrase: "вилки", offset: 50 });
  responses.push({ entries: [] });
  await user.selectOptions(screen.getByLabelText("Раздел памяти"), "Chess");
  await screen.findByText(/К гипотезе привязать заметку нельзя/);
  expect(calls.at(-1)).toMatchObject({
    phrase: null,
    offset: 0,
    scope: "Chess",
  });
  expect(screen.queryByRole("button", { name: "Добавить заметку" })).toBeNull();
  responses.push({ entries: [] });
  await user.selectOptions(screen.getByLabelText("Раздел памяти"), "Teaching");
  await user.type(screen.getByLabelText("Новая заметка игрока"), "Моя цель");
  await press("Добавить заметку");
  expect(calls.at(-1)).toMatchObject({
    scope: "Teaching",
    action: { Add: { source: null, text: "Моя цель" } },
  });
});

test("an obsolete save cannot refresh a replacement library", async () => {
  const { press, refresh } = setup();
  await press("Открыть память и стиль");
  let complete!: () => void;
  vi.mocked(invoke).mockImplementationOnce((_command, args) => {
    const { input } = args as { input: Input };
    return new Promise((resolve) => {
      complete = () => resolve({ ...input, conflict: false, revision: "8" });
    });
  });
  await press("Сохранить стиль");
  cleanup();
  await act(async () => {
    complete();
    await Promise.resolve();
  });
  expect(refresh).not.toHaveBeenCalled();
});
