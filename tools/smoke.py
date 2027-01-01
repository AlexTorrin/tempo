"""Verify the bundled Tauri UI through Linux accessibility, without a test bridge."""
import ctypes
import json
import os
import sqlite3
from pathlib import Path
import subprocess
import tempfile
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def descendants(node):
    yield node
    for i in range(node.get_child_count()):
        # A collection update can detach a row between these AT-SPI calls.
        child = node.get_child_at_index(i)
        if child is not None:
            yield from descendants(child)


def wait_for(app, predicate):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"Desktop exited: {app.returncode}")
        try:
            for node in descendants(Atspi.get_desktop(0)):
                if predicate(node):
                    return node
        except GLib.Error as error:
            # WebKit can retire an accessible between enumeration and lookup.
            if error.domain != "atspi_error" or error.code not in (0, 1):
                raise
            print("Retrying detached AT-SPI lookup:", error)
        time.sleep(0.1)
    raise TimeoutError(f"Missing desktop element: {predicate.__name__}")


def settings(node):
    return node.get_role() == Atspi.Role.PUSH_BUTTON and node.get_name() == "Настройки"


def version_value(node):
    return (node.get_role() == Atspi.Role.DESCRIPTION_VALUE
            and Atspi.Text.get_text(node, 0, -1) == version)


def content(node):
    if "Text" in node.get_interfaces():
        return Atspi.Text.get_text(node, 0, -1) or ""
    return ""


def named(text):
    def matches(node):
        return text in (node.get_name() or "") or text in content(node)
    matches.__name__ = text
    return matches


def click(app, label):
    button = wait_for(app, lambda node: node.get_role() in (Atspi.Role.PUSH_BUTTON, Atspi.Role.TOGGLE_BUTTON, Atspi.Role.CHECK_BOX)
                      and node.get_name() == label)
    if not button.do_action(0):
        raise RuntimeError(f"Cannot activate {label}")


def editable(node):
    return node.get_state_set().contains(Atspi.StateType.EDITABLE) and \
        node.get_state_set().contains(Atspi.StateType.ENABLED)


def submit(app, text, expected, label=None, action="Импортировать"):
    def matches(node):
        if not editable(node):
            return False
        name = node.get_name()
        if not label:
            return name.startswith(("Вставьте", "Введите"))
        # WebKitGTK can include a prefilled value in a wrapping label.
        return name == label or name == f"{label} {content(node)}"

    field = wait_for(app, matches)
    if not Atspi.Component.grab_focus(field):
        raise RuntimeError("Cannot focus notation")
    wait_for(app, lambda node: editable(node) and node.get_name() == field.get_name()
             and node.get_state_set().contains(Atspi.StateType.FOCUSED))
    # WebKitGTK exposes Text but not EditableText. Type through X11 on Xvfb.
    xdo = ctypes.CDLL("libxdo.so.3")
    xdo.xdo_new.restype = ctypes.c_void_p
    display = ctypes.c_void_p(xdo.xdo_new(None))
    if not display:
        raise RuntimeError("Cannot open X display")
    try:
        window = ctypes.c_ulong(0)
        if xdo.xdo_send_keysequence_window(display, window, b"ctrl+a", 20000):
            raise RuntimeError("Cannot replace input")
        for index, line in enumerate(text.split("\n")):
            if index and xdo.xdo_send_keysequence_window(display, window, b"Return", 5000):
                raise RuntimeError("Cannot enter newline")
            if line and xdo.xdo_enter_text_window(display, window, line.encode(), 20000):
                raise RuntimeError("Cannot enter notation")
    finally:
        xdo.xdo_free(display)
    try:
        wait_for(app, lambda node: editable(node) and content(node).strip() == text)
    except TimeoutError as error:
        raise RuntimeError(f"Expected input {text!r}, got {content(field)!r}") from error
    click(app, action)
    wait_for(app, named(expected))
    print("Native library:", expected)


def dialogue_after_restart(app):
    click(app, "Открыть #3")
    wait_for(app, named("Ход белых"))
    click(app, "Тренер")
    click(app, "Сохранённые диалоги")
    click(app, "Продолжить ветку #1")
    wait_for(app, named("Ваш ход: e6 d4"))
    wait_for(app, named("Ход принят"))
    click(app, "Показать следующий ход")
    wait_for(app, named("Ваш ход · 1/2 · e6"))
    click(app, "Вернуться к партии")
    wait_for(app, named("Только проверенный вариант"))
    wait_for(app, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
    wait_for(app, named("Белые снизу"))
    click(app, "Тренер")
    click(app, "Создать ветку после ответа 1")
    wait_for(app, named("Текущая ветка #2"))
    click(app, "Сохранённые диалоги")
    click(app, "Продолжить ветку #1")
    wait_for(app, named("Текущая ветка #1"))
    submit(app, "missing weakness", "Выводов с такой фразой", "Точная фраза в ваших выводах", "Найти предыдущие примеры")
    submit(app, "Check replies", "Check replies", "Точная фраза в ваших выводах", "Найти предыдущие примеры")
    click(app, "Открыть исходную позицию #1 · s:2")
    click(app, "Анализ")
    wait_for(app, named("4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1"))
    click(app, "Тренер")
    click(app, "Сохранённые диалоги")
    click(app, "Продолжить ветку #1")
    click(app, "Анализ")
    wait_for(app, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
    print("Native lesson release: offline resume without engine, e6 replay, exact-phrase examples at e4, restored c4 branch")
    print("Native dialogue: offline restart, restored c4 from another game, forked and resumed")


def seed_dependencies(database):
    # Test-only provenance chain in the disposable profile, with the app stopped.
    with sqlite3.connect(database) as db:
        db.executescript("""
            INSERT INTO memories(id,scope,node,body,kind,sample,exceptions,confidence)
              VALUES(101,2,(SELECT min(id) FROM nodes),'Fixture pattern','pattern',5,1,80);
            INSERT INTO memories(id,scope,body,kind) VALUES
              (102,4,'Fixture summary','summary'),(103,4,'Fixture nested summary','summary');
            INSERT INTO memory_inputs VALUES(102,101),(103,102);
            INSERT INTO memory_search(rowid,body) SELECT id,body FROM memories WHERE id>=101;
            UPDATE collection_state SET revision=revision+1 WHERE id=1;
        """)


def memory_after_restart(app, exports):
    click(app, "Настройки")
    click(app, "Открыть память и стиль")
    wait_for(app, lambda node: editable(node) and content(node) == "Ask first")
    wait_for(app, named("Вывод на основе партий"))
    click(app, "Забыть")
    click(app, "Удалить заметку и зависимые сводки")
    wait_for(app, named("Заметок не найдено."))
    with sqlite3.connect(exports.parent / "tempo.sqlite3") as db:
        for table in ("memories", "memory_search"):
            assert db.execute(f"SELECT count(*) FROM {table} WHERE rowid>=101").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM memory_inputs").fetchone() == (0,)
        assert db.execute("SELECT body FROM memories WHERE id=1").fetchone() == ("Check replies",)
    print("Native memory: forgot a pattern, both dependent summaries and FTS rows")
    link = wait_for(app, lambda node: node.get_role() == Atspi.Role.CHECK_BOX
                    and named("Связать с текущим ходом")(node))
    if not link.do_action(0):
        raise RuntimeError("Cannot link the note to e4")
    submit(app, "Check threats", "Слова игрока", label="Новая заметка игрока",
           action="Добавить заметку")
    wait_for(app, named("Узел исходной партии s:"))
    submit(app, "missing", "Заметок не найдено.", label="Точная фраза", action="Найти заметки")
    submit(app, "Check threats", "Слова игрока", label="Точная фраза", action="Найти заметки")
    click(app, "Экспорт в JSON")
    wait_for(app, named("Заметка сохранена в JSON"))
    [saved] = exports.glob("*.json")
    original = saved.read_text()
    document = json.loads(original)
    entry = document["entry"]
    assert document["scope"] == "Profile" and "Ask first" not in original
    assert entry["text"] == "Check threats" and entry["origin"] == "Player"
    assert entry["source"]["game"] == "1" and entry["source"]["record"] == "1"
    wait_for(app, named("Узел исходной партии " + entry["source"]["node"]))
    click(app, "Исправить заметку")
    submit(app, "Check threats first", "Сохранено на устройстве.",
           label="Исправить заметку", action="Сохранить исправление")
    click(app, "Забыть")
    click(app, "Отмена")
    wait_for(app, named("Check threats first"))
    click(app, "Забыть")
    click(app, "Удалить заметку и зависимые сводки")
    wait_for(app, named("Заметка и зависимые сводки удалены."))
    assert saved.read_text() == original
    click(app, "Вернуть сократический стиль")
    wait_for(app, named("Сохранено на устройстве."))
    click(app, "Партии")
    click(app, "Настройки")
    click(app, "Открыть память и стиль")
    wait_for(app, named("Заметок не найдено."))
    wait_for(app, named("Стиль тренера · Сократический"))
    wait_for(app, lambda node: editable(node) and node.get_name() == "Личные пожелания к стилю"
             and not content(node).strip())
    print("Native memory: restored style, linked e4, searched, exported JSON, corrected, cancelled, forgot and reset")


def select_fixture_engine(app, directory):
    executable = directory / "stockfish"
    executable.write_text("""#!/bin/sh
cd "$(dirname "$0")" || exit 1
echo start >> starts
read -r line
echo 'id name Stockfish smoke'
echo 'option name Hash type spin default 16 min 1 max 64'
echo 'option name Threads type spin default 1 min 1 max 4'
echo 'option name MultiPV type spin default 1 min 1 max 5'
echo 'option name UCI_ShowWDL type check default false'
echo uciok
while read -r line; do
 case "$line" in
    isready) echo readyok ;;
    'setoption name MultiPV value 5') five=yes ;;
    position*) position=$line; echo "$line" > position ;;
    'go nodes 20000'*)
        test -f retry || exit 1
        wdl='200 600 200'
        case "$position $line" in
            *'moves d2d4 d7d5 '*) move=g1f3 ;;
            *'moves d2d4 '*) move=d7d5 ;;
            *'searchmoves d2d4') move=d2d4 ;;
            *'moves c2c4 '*) move=e7e5 ;;
            *'moves e2e4 e7e5 '*) move=g1f3 ;;
            *'moves e2e4 e7e6 '*) move=d2d4 ;;
            *'moves e2e4 '*'searchmoves e7e6') move=e7e6; wdl='150 600 250' ;;
            *'moves e2e4 '*'searchmoves e7e5') move=e7e5; wdl='0 400 600' ;;
            *'moves e2e4 '*) move=c7c5 ;;
            *) move=e2e4 ;;
        esac
        reply=''
        test "$move" = c7c5 && reply=' g1f3'
        test "$move" = e7e6 && reply=' d2d4'
        echo "info depth 3 multipv 1 score cp -10 wdl $wdl nodes 99 pv $move$reply"
        if test "$five" = yes; then
            case "$position" in
                *'moves e2e4') alternatives='e7e5 e7e6 d7d5 g8f6' ;;
                *) alternatives='d2d4 c2c4 g1f3 b1c3' ;;
            esac
            rank=1
            for other in $alternatives; do
                rank=$((rank+1))
                echo "info depth 3 multipv $rank score cp -${rank}0 wdl $wdl nodes 99 pv $other"
            done
        fi
        echo "bestmove $move" ;;
    quit) exit 0 ;;
 esac
done
""")
    executable.chmod(0o700)
    click(app, "Настройки")
    click(app, "Выбрать Stockfish")
    dialog = wait_for(app, lambda node: node.get_role() == Atspi.Role.DIALOG
                      and node.get_name() == "Stockfish")
    field = next(node for node in descendants(dialog) if editable(node)
                 and "EditableText" in node.get_interfaces())
    if not Atspi.EditableText.set_text_contents(field, str(executable)):
        raise RuntimeError("Cannot enter native engine selection")
    click(app, "Доверять программе")
    wait_for(app, named("Выбор Stockfish сохранён"))
    click(app, "Анализ")
    return executable


def engine_retry(app, directory):
    executable = select_fixture_engine(app, directory)
    click(app, "Stockfish и разбор партии")
    click(app, "Анализировать позицию")
    wait_for(app, named("Анализ не удался"))
    wait_for(app, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
    assert (directory / "position").read_text().strip().endswith(" moves c2c4")
    assert len((directory / "starts").read_text().splitlines()) == 2
    (directory / "retry").touch()
    click(app, "Повторить анализ")
    wait_for(app, named("+0.1"))
    wait_for(app, named("1... e5"))
    click(app, "Анализировать позицию")
    wait_for(app, named("Из кэша"))
    assert len((directory / "starts").read_text().splitlines()) == 3
    click(app, "Быстрый разбор")
    wait_for(app, named("Проверено ходов: Белые 1/1 · Чёрные 1/1"))
    wait_for(app, named("2 · Чёрные · e7e5 · Зевок"))
    click(app, "Пересчитать 2 · e7e5")
    wait_for(app, named("Stockfish #6"))
    click(app, "Сравнить ход 2 · e7e5")
    wait_for(app, named("Сыграно: e5"))
    wait_for(app, named("Нет проверенного ответа"))
    wait_for(app, named("Выбор движка: c5"))
    wait_for(app, named("c5 Nf3"))
    click(app, "Доска сравнения")
    wait_for(app, named("4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq e6 0 2"))
    # WebKit may insert line breaks in the narrow analysis panel.
    def pawn_on_e5(node):
        return (node.get_role() in (Atspi.Role.PUSH_BUTTON, Atspi.Role.TOGGLE_BUTTON)
                and "Фигура на поле pe5" in " ".join((node.get_name() or "").split()))

    fact = wait_for(app, pawn_on_e5)
    if not fact.do_action(0):
        raise RuntimeError("Cannot pin e5")
    wait_for(app, named("Выделенные поля: e5"))
    wait_for(app, named("Закреплено"))
    click(app, "Выбор движка: c5")
    wait_for(app, named("2p5/4P3/8/PPPP1PPP/RNBQKBNR w KQkq c6 0 2"))
    click(app, "До хода")
    wait_for(app, named("4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1"))
    click(app, "Перевернуть доску сравнения")
    click(app, "Доска сравнения")
    wait_for(app, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
    click(app, "Закрыть сравнение 2 · e7e5")
    wait_for(app, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
    print("Native comparison: e5 evidence only, c5 Nf3, c4 preserved")
    print("Native review: source e4 e5 from c4, Black blunder, fresh root #6")
    click(app, "Партии")
    click(app, "Включить авторазбор")
    wait_for(app, named("Партий в очереди с учётом повторных попыток: 0"))
    click(app, "Приостановить авторазбор")
    wait_for(app, named("Включить авторазбор"))
    print("Native background: drained two games offline and paused")
    click(app, "Анализ")
    click(app, "Покажи проверенный вариант")
    click(app, "Тренер")
    wait_for(app, named("Текущая ветка #1"))
    click(app, "Анализ")
    wait_for(app, named("Только проверенный вариант"))
    wait_for(app, lambda node: editable(node) and node.get_name().startswith("Ход в UCI"))
    click(app, "Показать следующий ход")
    wait_for(app, named("4p3/2P5/8/PP1PPPPP/RNBQKBNR w KQkq e6 0 2"))
    wait_for(app, named("Ход чёрных"))
    wait_for(app, lambda node: editable(node) and node.get_name().startswith("Ход в UCI"))
    click(app, "Вернуться к позиции (Esc)")
    wait_for(app, named("Исходная позиция восстановлена"))
    wait_for(app, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
    print("Native coach: traced e5 with Black c4 board and UCI still playable, dismissed without changing the hypothesis")
    click(app, "Почему изменилась позиция? · 2")
    wait_for(app, named("Как бы вы сыграли здесь?"))
    wait_for(app, named("4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1"))
    click(app, "Показать подсказку")
    wait_for(app, named("Сделайте ход с поля: c7"))
    submit(app, "e7e4", "Недопустимый ход", "Ход в UCI (e2e4, e7e8n)", "Проверить мой ход")
    submit(app, "e7e6", "Ход принят", "Ход в UCI (e2e4, e7e8n)", "Проверить мой ход")
    wait_for(app, named("Ваш ход: e6 d4"))
    click(app, "Показать следующий ход")
    click(app, "Показать следующий ход")
    wait_for(app, named("Ваш ход · 2/2 · d4"))
    click(app, "Сыграно: e5")
    wait_for(app, named("Нет проверенного ответа"))
    click(app, "Выбор движка: c5 Nf3")
    click(app, "Показать следующий ход")
    click(app, "Показать следующий ход")
    wait_for(app, named("Выбор движка · 2/2 · Nf3"))
    submit(app, "Check replies", "Вывод сохранён #1", "Вывод из урока", "Сохранить вывод с позицией")
    # Navigate away without closing the durable wait; resume after restart.
    click(app, "Партии")
    click(app, "Открыть #3")
    wait_for(app, named("Ход белых"))
    click(app, "Партии")
    click(app, "Открыть #1")
    click(app, "1 · c4 · Гипотеза")
    wait_for(app, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
    print("Native lesson: c7 hint, illegal retry, accepted e6 d4, replayed c5 Nf3, restored c4")
    executable.write_text("changed")
    click(app, "Анализировать позицию")
    wait_for(app, named("снова выберите Stockfish"))
    print("Native Stockfish: c4 history, two crashes, retry, Black PV, cache and replacement rejection")


metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]))
version = next(p["version"] for p in metadata["packages"] if p["name"] == "desktop")
binary = Path(metadata["target_directory"]) / "debug" / "desktop"
with tempfile.TemporaryDirectory() as profile:
    env = dict(os.environ, XDG_DATA_HOME=profile, XDG_CONFIG_HOME=profile,
               XDG_CACHE_HOME=profile, GDK_BACKEND="x11", GTK_MODULES="gail:atk-bridge")
    database = Path(profile) / "app.tempo.chess" / "tempo.sqlite3"
    database.mkdir(parents=True)
    with subprocess.Popen([binary], env=env) as process:
        try:
            wait_for(process, named("Библиотека недоступна"))
            database.rmdir()
            click(process, "Повторить")
            click(process, "Партии")
            wait_for(process, named("Пока нет партий"))
            submit(process, '[White "Анна"]\n[Black "Bob"]\n\n1.e4 (1.d4) e5 *\n\n1.e5 *', "Нелегальный")
            wait_for(process, named("Анна — Bob"))
            click(process, "FEN")
            submit(process, "7k/8/8/8/8/8/8/7K b - - 0 42", "Партий: 1 · Этюдов: 1")
            click(process, "Вручную")
            submit(process, "d4 d5", "Партий: 2 · Этюдов: 1")
            click(process, "Открыть #1")
            click(process, "1 · d4 · Из PGN")
            wait_for(process, named("Ход чёрных"))
            click(process, "Начальная позиция")
            submit(process, "e2e5", "Нелегальный ход. Доска", label="Ход в UCI (e2e4, e7e8n)", action="Сделать пробный ход")
            submit(process, "c2c4", "Гипотеза", label="Ход в UCI (e2e4, e7e8n)", action="Сделать пробный ход")
            wait_for(process, named("Белые снизу"))
            engine_retry(process, Path(profile))
            click(process, "Партии")
            submit(process, "Training", "Добавлено в коллекцию.", label="Новая или существующая коллекция",
                   action="Добавить в коллекцию")
            exports = database.parent / "exports"
            exports.touch()
            click(process, "Экспортировать PGN")
            wait_for(process, named("Не удалось экспортировать PGN"))
            exports.unlink()
            click(process, "Экспортировать PGN")
            wait_for(process, named("PGN сохранён"))
            [saved] = exports.glob("*.pgn")
            pgn = saved.read_text()
            for token in ['[White "Анна"]', '1. e4', '(1. d4)', '(1. c4 {Tempo hypothesis})', '1... e5 *']:
                if token not in pgn:
                    raise RuntimeError(f"Incomplete PGN: {token}")
            print("Native export: recovered from blocked path, verified e4, d4 and trial c4")
            submit(process, "bad/name", "Проверьте аккаунт", label="Публичное имя игрока", action="Добавить аккаунт")
            submit(process, "Alice", "Аккаунт добавлен", label="Публичное имя игрока", action="Добавить аккаунт")
            click(process, "Офлайн · Включить сеть")
            wait_for(process, named("Сеть включена"))
            click(process, "Остановить обновление и выключить сеть")
            wait_for(process, named("Сеть выключена. Сохранённые партии доступны"))
            button = wait_for(process, settings)
            if not button.do_action(0):
                raise RuntimeError("Cannot activate Settings")
            value = wait_for(process, version_value)
            print("Native Settings version:", Atspi.Text.get_text(value, 0, -1))
            click(process, "Открыть память и стиль")
            submit(process, "Ask first", "Сохранено на устройстве.",
                   label="Личные пожелания к стилю", action="Сохранить стиль")
            click(process, "Настройки моделей")
            wait_for(process, named("LM Studio · на этот сеанс"))
            wait_for(process, named("Нет сети. Для проверки OpenAI"))
            click(process, "Остановить проверки и завершить сеанс OpenAI")
            wait_for(process, named("Остановлено. Ключ сеанса удалён."))
            click(process, "Создать копию")
            wait_for(process, named("Резервная копия сохранена"))
            [snapshot] = (database.parent / "backups").glob("*.sqlite3")
            click(process, "Партии")
            click(process, "Убрать из коллекции «Training» · #1")
            wait_for(process, named("Запись убрана из коллекции"))
            click(process, "Настройки")
            click(process, "Показать все копии")
            click(process, "Восстановить из копии")
            original = snapshot.read_bytes()
            snapshot.write_bytes(b"corrupt")
            click(process, "Заменить библиотеку")
            wait_for(process, named("Не удалось восстановить библиотеку"))
            snapshot.write_bytes(original)
            click(process, "Показать все копии")
            click(process, "Восстановить из копии")
            click(process, "Заменить библиотеку")
            wait_for(process, named("Библиотека восстановлена"))
            print("Native backup: rejected corruption and restored the selected snapshot")
        finally:
            process.terminate()
    seed_dependencies(database)
    with subprocess.Popen([binary], env=env) as process:
        try:
            wait_for(process, named("Белые снизу"))
            wait_for(process, named("rnbqkbnr/pppppppp/8/8/2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
            click(process, "Партии")
            wait_for(process, named("Партий: 2 · Этюдов: 1"))
            wait_for(process, named("Анна — Bob"))
            wait_for(process, named("Lichess · Alice"))
            click(process, "Отключить аккаунт Lichess · Alice")
            wait_for(process, named("Аккаунт отключён"))
            print("Native accounts: invalid name, offline toggle, restore, restart and disconnect")
            print("Native board: restored c4 hypothesis and white orientation")
            dialogue_after_restart(process)
            click(process, "Анализ")
            click(process, "Stockfish и разбор партии")
            click(process, "Загрузить сохранённый разбор")
            wait_for(process, named("Stockfish #6"))
            click(process, "2 · Чёрные · e7e5 · Зевок")
            wait_for(process, named("4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1"))
            print("Native review: restored evidence, jumped to the position before e5")
            click(process, "Партии")
            click(process, "Убрать из коллекции «Training» · #1")
            wait_for(process, named("Запись убрана из коллекции"))
            print("Native collection: restored Training and removed game #1")
            submit(process, "Nobody", "Подходящих записей нет.", label="Игрок", action="Найти")
            submit(process, "АННА", "Анна — Bob", label="Игрок", action="Найти")
            submit(process, '[White "Анна"]\n[Black "Bob"]\n\n1.e4 (1.d4) e5 *\n\n1.e5 *', "Уже в библиотеке")
            memory_after_restart(process, exports)
        finally:
            process.terminate()

# Separate disposable profile: do not change the existing lesson's source IDs.
with tempfile.TemporaryDirectory() as profile:
    env = dict(os.environ, XDG_DATA_HOME=profile, XDG_CONFIG_HOME=profile,
               XDG_CACHE_HOME=profile, GDK_BACKEND="x11", GTK_MODULES="gail:atk-bridge")
    database = Path(profile) / "app.tempo.chess" / "tempo.sqlite3"
    with subprocess.Popen([binary], env=env) as process:
        try:
            wait_for(process, named("Сохранить как партию"))
            select_fixture_engine(process, Path(profile))
            (Path(profile) / "retry").touch()
            click(process, "Автооценка")
            wait_for(process, named("-0.1"))
            wait_for(process, named("-0.5"))
            submit(process, "e2e5", "Нелегальный ход. Доска",
                   "Ход в UCI (e2e4, e7e8n)", "Сделать пробный ход")
            click(process, "Сыграть до хода: 1. e4")
            wait_for(process, named("1 · e4 · Гипотеза"))
            wait_for(process, named("+0.1"))
            wait_for(process, named("+0.5"))
            wait_for(process, named("Сыграть до хода: 2. Nf3"))
            assert (Path(profile) / "position").read_text().strip().endswith(" moves e2e4")
            click(process, "Автооценка")
            wait_for(process, named("Усилить давление на центр"))
            click(process, "Какие риски?")
            wait_for(process, named("Ослаблено пешечное прикрытие"))
            click(process, "Начальная позиция")
            submit(process, "c2c4", "1 · c4 · Гипотеза",
                   "Ход в UCI (e2e4, e7e8n)", "Сделать пробный ход")
            with sqlite3.connect(database) as db:
                for table in ("imports", "games", "records", "nodes", "positions", "engine_runs", "quick_jobs"):
                    assert db.execute(f"SELECT count(*) FROM {table}").fetchone() == (0,)
                db.execute("""CREATE TRIGGER fail_default_save BEFORE INSERT ON nodes
                    BEGIN SELECT RAISE(ABORT,'default save failure'); END""")
            click(process, "Сохранить как партию")
            wait_for(process, named("Не удалось сохранить вариант"))
            wait_for(process, named("1 · c4 · Гипотеза"))
            with sqlite3.connect(database) as db:
                assert db.execute("SELECT count(*) FROM imports").fetchone() == (0,)
                db.execute("DROP TRIGGER fail_default_save")
            click(process, "Сохранить как партию")
            wait_for(process, named("Сохранено в библиотеке"))
            submit(process, "e7e5", "2 · e5 · Гипотеза",
                   "Ход в UCI (e2e4, e7e8n)", "Сделать пробный ход")
            print("Native default: legal branches, zero pre-save content, failed save rollback and explicit retry")
        finally:
            process.terminate()
    with subprocess.Popen([binary], env=env) as process:
        try:
            wait_for(process, named("Сохранить как партию"))
            wait_for(process, named("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"))
            wait_for(process, named("Белые снизу"))
            click(process, "Автооценка")
            wait_for(process, named("-0.5"))
            click(process, "Сыграть до хода: 1. e4")
            wait_for(process, named("Сыграть до хода: 2. Nf3"))
            click(process, "Автооценка")
            click(process, "Сыграть до хода: 2. Nf3")
            wait_for(process, named("3 · Nf3 · Гипотеза"))
            with sqlite3.connect(database) as db:
                assert db.execute("SELECT count(*) FROM games").fetchone() == (1,)
                assert db.execute("SELECT count(*) FROM nodes").fetchone() == (3,)
                assert db.execute("SELECT count(*) FROM nodes WHERE san='e5'").fetchone() == (0,)
                assert db.execute("SELECT count(*) FROM engine_runs").fetchone() == (0,)
                assert db.execute("SELECT default_board FROM workspace").fetchone() == (1,)
            click(process, "Партии")
            click(process, "Открыть #1")
            click(process, "1 · c4 · Из PGN")
            wait_for(process, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
        finally:
            process.terminate()
    with subprocess.Popen([binary], env=env) as process:
        try:
            wait_for(process, named("2P5/8/PP1PPPPP/RNBQKBNR b KQkq c3 0 1"))
            with sqlite3.connect(database) as db:
                assert db.execute("SELECT default_board FROM workspace").fetchone() == (0,)
            click(process, "Партии")
            click(process, "Временная доска")
            wait_for(process, named("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"))
            print("Native default: unsaved e5 discarded, default orientation and selected c4 source restored across restarts")
        finally:
            process.terminate()
