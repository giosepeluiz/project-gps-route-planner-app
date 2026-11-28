import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useId, useRef, useState } from "react";
import type { Messages } from "../i18n";
import { installUpdate, type UpdateInfo } from "../lib/engine";

interface Props {
  t: Messages;
  info: UpdateInfo;
  onClose: () => void;
}

type Phase = "idle" | "downloading" | "allow" | "failed";

/** Instalação direta: o Windows (instalador) e o Android (APK). No Linux a pessoa baixa pela página. */
const isDirect = (info: UpdateInfo) => /(-setup\.exe|\.apk)$/i.test(info.assetName);

/**
 * "Nova versão X": mostra as notas da release e atualiza (baixa, confere e abre o instalador).
 * Na primeira vez o Android pede para permitir instalar apps deste app; depois de permitir, é só
 * tocar em Atualizar agora de novo.
 */
export function UpdateDialog({ t, info, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [phase, setPhase] = useState<Phase>("idle");
  const u = t.update;
  const direct = isDirect(info);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  const install = async () => {
    setPhase("downloading");
    try {
      const done = await installUpdate(info);
      if (done) ref.current?.close();
      else setPhase("allow");
    } catch {
      setPhase("failed");
    }
  };

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onClose={onClose}
      className="m-auto max-h-[calc(100dvh-2rem)] w-[min(30rem,calc(100vw-2rem))] overflow-y-auto rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50"
    >
      <div className="flex flex-col gap-3 px-6 pb-5 pt-6">
        <div>
          <h2 id={titleId} className="text-lg font-semibold">
            {u.title(info.version)}
          </h2>
          <p className="mt-0.5 text-xs text-muted">{u.lead}</p>
        </div>

        {info.notes.trim() !== "" && (
          <section aria-label={u.notes} className="flex flex-col gap-1">
            <h3 className="text-2xs font-semibold uppercase tracking-[0.06em] text-muted">{u.notes}</h3>
            <p className="max-h-56 overflow-y-auto whitespace-pre-wrap break-words rounded-[var(--radius)] bg-sunken p-3 text-xs leading-relaxed text-ink-2">
              {info.notes.trim()}
            </p>
          </section>
        )}

        {phase === "downloading" && (
          <p role="status" className="text-compact text-muted">
            {u.downloading}
          </p>
        )}
        {phase === "allow" && (
          <p role="status" className="text-compact text-amber-700 dark:text-amber-300">
            {u.allowSource}
          </p>
        )}
        {phase === "failed" && (
          <p role="alert" className="text-compact text-red-700 dark:text-red-400">
            {u.failed}
          </p>
        )}
        {!direct && <p className="text-xs text-muted">{u.manualHint}</p>}

        <div className="flex flex-row-reverse gap-2">
          {direct ? (
            <button
              type="button"
              autoFocus
              disabled={phase === "downloading"}
              onClick={() => void install()}
              className="min-h-10 flex-1 rounded-[var(--radius)] bg-accent px-4 py-2 text-sm font-semibold text-on-ink hover:opacity-90 disabled:opacity-60"
            >
              {u.now}
            </button>
          ) : (
            <button
              type="button"
              autoFocus
              disabled={info.pageUrl === ""}
              onClick={() => void openUrl(info.pageUrl)}
              className="min-h-10 flex-1 rounded-[var(--radius)] bg-accent px-4 py-2 text-sm font-semibold text-on-ink hover:opacity-90 disabled:opacity-60"
            >
              {u.openPage}
            </button>
          )}
          <button
            type="button"
            disabled={phase === "downloading"}
            onClick={() => ref.current?.close()}
            className="min-h-10 flex-1 rounded-[var(--radius)] border border-line-strong px-4 py-2 text-sm font-medium text-ink-2 hover:bg-hover disabled:opacity-60"
          >
            {u.later}
          </button>
        </div>
      </div>
    </dialog>
  );
}
