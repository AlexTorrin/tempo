import { useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  Library,
  Settings2,
  Moon,
  Sun,
  ChessKnight,
  ChartLine,
  MessagesSquare,
} from "lucide-react";
import { Group, Panel, Separator } from "react-resizable-panels";
import { coach, text } from "../shared/i18n";
import { Settings } from "../pages/settings";
import { StockfishSession } from "../features/stockfish";
import { Games, useLibrary } from "../pages/games";

const narrow = window.matchMedia("(max-width: 720px)");
function subscribe(update: () => void) {
  narrow.addEventListener("change", update);
  return () => narrow.removeEventListener("change", update);
}

export function App() {
  const library = useLibrary();
  const [mode, navigate] = useState("analysis");
  const main = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (main.current) main.current.scrollTop = 0;
  }, [mode]);
  const settings = mode === "settings";
  const modes = [
    ["analysis", text.analysis, ChartLine],
    ["games", text.games, Library],
    ["coach", coach.title, MessagesSquare],
    ["settings", text.settings, Settings2],
  ] as const;
  const current = modes.find(([id]) => id === mode) ?? modes[0];
  const [dark, setDark] = useState(
    () => window.matchMedia("(prefers-color-scheme: dark)").matches,
  );
  const navigation = (
    <nav aria-label={text.navigation}>
      <strong>
        <ChessKnight aria-hidden />
        Tempo
      </strong>
      {modes.map(([id, label, Icon]) => (
        <button
          key={id}
          aria-current={current[0] === id ? "page" : undefined}
          onClick={() => navigate(id)}
        >
          <Icon aria-hidden />
          {label}
        </button>
      ))}
    </nav>
  );
  return (
    <Layout navigation={navigation} dark={dark}>
      <main ref={main} aria-label={current[1]}>
        {mode !== "analysis" && (
          <header>
            <h1>{current[1]}</h1>
            {settings && (
              <button
                aria-label={dark ? text.light : text.dark}
                onClick={() => setDark(!dark)}
              >
                {dark ? <Sun aria-hidden /> : <Moon aria-hidden />}
                {dark ? text.light : text.dark}
              </button>
            )}
          </header>
        )}
        <StockfishSession
          restored={library.reply?.restored_engine}
          openSettings={() => navigate("settings")}
        >
          {settings ? (
            <Settings library={library} />
          ) : (
            <Games
              library={library}
              mode={mode}
              analyze={() => navigate("analysis")}
            />
          )}
        </StockfishSession>
      </main>
    </Layout>
  );
}

function Layout({
  navigation,
  dark,
  children,
}: {
  navigation: React.ReactNode;
  dark: boolean;
  children: React.ReactNode;
}) {
  const compact = useSyncExternalStore(subscribe, () => narrow.matches);
  return (
    <div className={dark ? "shell dark" : "shell"}>
      {compact && navigation}
      {/* Only the navigation changes parents. The board and its requests stay mounted. */}
      <Group orientation="horizontal" className="workspace-shell">
        {!compact && (
          <Panel
            id="navigation"
            defaultSize={Number(localStorage.getItem("navigationWidth")) || 256}
            minSize={192}
            maxSize={340}
            groupResizeBehavior="preserve-pixel-size"
            onResize={({ inPixels }) =>
              localStorage.setItem("navigationWidth", String(inPixels))
            }
          >
            {navigation}
          </Panel>
        )}
        {!compact && <Separator aria-label={text.resize} />}
        <Panel id="workspace">{children}</Panel>
      </Group>
    </div>
  );
}
