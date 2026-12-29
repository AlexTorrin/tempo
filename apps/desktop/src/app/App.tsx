import { useState, useSyncExternalStore } from "react";
import { Library, Settings2, Moon, Sun, ChessKnight } from "lucide-react";
import { Group, Panel, Separator } from "react-resizable-panels";
import { text } from "../shared/i18n";
import { Settings } from "../pages/settings";
import { Games, useLibrary } from "../pages/games";

const narrow = window.matchMedia("(max-width: 720px)");
function subscribe(update: () => void) {
  narrow.addEventListener("change", update);
  return () => narrow.removeEventListener("change", update);
}

export function App() {
  const library = useLibrary();
  const compact = useSyncExternalStore(subscribe, () => narrow.matches);
  const [settings, setSettings] = useState(false);
  const [dark, setDark] = useState(
    () => window.matchMedia("(prefers-color-scheme: dark)").matches,
  );
  const navigation = (
    <nav aria-label={text.navigation}>
      <strong>
        <ChessKnight aria-hidden />
        Tempo
      </strong>
      <button
        aria-current={!settings ? "page" : undefined}
        onClick={() => setSettings(false)}
      >
        <Library aria-hidden />
        {text.games}
      </button>
      <button
        aria-current={settings ? "page" : undefined}
        onClick={() => setSettings(true)}
      >
        <Settings2 aria-hidden />
        {text.settings}
      </button>
    </nav>
  );
  const content = (
    <main>
      <header>
        <h1>{settings ? text.settings : text.games}</h1>
        <button
          aria-label={dark ? text.light : text.dark}
          onClick={() => setDark(!dark)}
        >
          {dark ? <Sun aria-hidden /> : <Moon aria-hidden />}
        </button>
      </header>
      {settings ? <Settings library={library} /> : <Games library={library} />}
    </main>
  );
  return (
    <div className={dark ? "shell dark" : "shell"}>
      {compact ? (
        <>
          {navigation}
          {content}
        </>
      ) : (
        <Group orientation="horizontal">
          <Panel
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
          <Separator aria-label={text.resize} />
          <Panel>{content}</Panel>
        </Group>
      )}
    </div>
  );
}
