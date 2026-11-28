import { useEffect, useId, useRef } from "react";

interface Props {
  title: string;
  body: string;
  yes: string;
  no: string;
  onYes: () => void;
  /** Recusou, ou fechou com Esc / clique fora. */
  onNo: () => void;
  /** Resposta destrutiva (apagar): o botão de confirmar fica em destaque escuro. */
  danger?: boolean;
}

/** Pergunta de sim ou não, no estilo das outras caixas do app. */
export function ConfirmDialog({ title, body, yes, no, onYes, onNo, danger = false }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const chose = useRef(false);
  const titleId = useId();
  const bodyId = useId();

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
      aria-labelledby={titleId}
      aria-describedby={bodyId}
      onClose={() => {
        if (!chose.current) onNo();
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) ref.current?.close();
      }}
      className="m-auto w-[min(30rem,calc(100vw-2rem))] rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50"
    >
      <div className="flex flex-col gap-4 px-6 pb-5 pt-6">
        <h2 id={titleId} className="text-lg font-semibold">
          {title}
        </h2>
        <p id={bodyId} className="text-sm text-ink-2">
          {body}
        </p>
        <div className="flex flex-row-reverse gap-2">
          <button
            type="button"
            autoFocus={!danger}
            onClick={() => choose(onYes)}
            className={`min-h-10 flex-1 rounded-[var(--radius)] px-4 py-2 text-sm font-semibold hover:opacity-90 ${
              danger ? "bg-ink text-on-ink" : "bg-accent text-on-ink"
            }`}
          >
            {yes}
          </button>
          <button
            type="button"
            autoFocus={danger}
            onClick={() => choose(onNo)}
            className="min-h-10 flex-1 rounded-[var(--radius)] border border-line-strong px-4 py-2 text-sm font-medium text-ink-2 hover:bg-hover"
          >
            {no}
          </button>
        </div>
      </div>
    </dialog>
  );
}
