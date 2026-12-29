import { useEffect, useState } from "react";
import { RotateCw } from "lucide-react";
import { getAppInfo, type AppInfo } from "../../shared/ipc";
import { text } from "../../shared/i18n";

export function Settings() {
  const [attempt, setAttempt] = useState(0);
  const [info, setInfo] = useState<AppInfo | "error" | null>(null);

  useEffect(() => {
    let active = true;
    void getAppInfo().then(
      (result) => {
        if (active) setInfo(result);
      },
      () => {
        if (active) setInfo("error");
      },
    );
    return () => {
      active = false;
    };
  }, [attempt]);

  return (
    <section className="settings">
      <h2>{text.about}</h2>
      {!info ? (
        <p role="status">{text.loading}</p>
      ) : info === "error" ? (
        <>
          <p role="alert">{text.error}</p>
          <button
            onClick={() => {
              setInfo(null);
              setAttempt(attempt + 1);
            }}
          >
            <RotateCw aria-hidden size={16} />
            {text.retry}
          </button>
        </>
      ) : (
        <dl>
          <dt>{text.version}</dt>
          <dd>{info.version}</dd>
          <dt>{text.platform}</dt>
          <dd>{info.platform}</dd>
        </dl>
      )}
    </section>
  );
}
