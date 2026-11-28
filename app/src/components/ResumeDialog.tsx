import { useEffect, useRef } from "react";
import type { Messages } from "../i18n";

interface Props {
  t: Messages;
  /** Resumo do que está guardado (ex.: "3 paradas"). */
  summary: string;
  onContinue: () => void;
  onFresh: () => void;
}

/** Ao abrir com uma rota guardada: continuar ou começar do zero (igual ao do site). */
export function ResumeDialog({ t, summary, onContinue, onFresh }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const chose = useRef(false);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  const choose = (fn: () => void) => {
    chose.current = true;
    ref.current?.close();
    fn();
  };

  return (
    <dialog
      ref={ref}
      aria-labelledby="retomar-titulo"
      aria-describedby="retomar-texto"
      // Esc ou clique fora: continua (não apaga nada sem a pessoa pedir).
      onClose={() => {
        if (!chose.current) onContinue();
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) ref.current?.close();
      }}
      className="m-auto w-[min(30rem,calc(100vw-2rem))] rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50"
    >
      <div className="flex flex-col gap-4 px-6 pb-5 pt-6">
        <h2 id="retomar-titulo" className="text-lg font-semibold">
          {t.resume.title}
        </h2>
        <div id="retomar-texto" className="flex flex-col gap-2 text-sm text-ink-2">
          <p>{t.resume.body(summary)}</p>
          <p className="text-xs text-muted">{t.resume.note}</p>
        </div>
        <div className="flex flex-row-reverse gap-2">
          <button
            type="button"
            autoFocus
            onClick={() => choose(onContinue)}
            className="min-h-10 flex-1 py-2 rounded-[var(--radius)] bg-accent px-4 text-sm font-semibold text-on-ink hover:opacity-90"
          >
            {t.resume.continue}
          </button>
          <button
            type="button"
            onClick={() => choose(onFresh)}
            className="min-h-10 flex-1 py-2 rounded-[var(--radius)] border border-line-strong px-4 text-sm font-medium text-ink-2 hover:bg-hover"
          >
            {t.resume.fresh}
          </button>
        </div>
      </div>
    </dialog>
  );
}
