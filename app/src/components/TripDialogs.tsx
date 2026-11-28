import { useEffect, useRef } from "react";
import type { Messages } from "../i18n";

function useModal() {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);
  return ref;
}

const dialogClass =
  "m-auto w-[min(30rem,calc(100vw-2rem))] rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50";

/** Aviso de que o planejador não é um GPS de navegação. Antes da primeira viagem. */
export function TripWarningDialog({ t, onAware, onCancel }: { t: Messages; onAware: () => void; onCancel: () => void }) {
  const ref = useModal();
  return (
    <dialog
      ref={ref}
      aria-labelledby="aviso-viagem-titulo"
      onClose={onCancel}
      onCancel={onCancel}
      className={dialogClass}
    >
      <div className="flex flex-col gap-3 px-6 pb-5 pt-6">
        <h2 id="aviso-viagem-titulo" className="text-base font-semibold">
          {t.trip.warningTitle}
        </h2>
        <p className="text-sm font-medium">{t.trip.warningLead}</p>
        <p className="text-compact leading-relaxed text-ink-2">{t.trip.warningBody}</p>
        <p className="rounded-[var(--radius)] bg-amber-500/15 px-3 py-2 text-xs font-medium text-amber-800 dark:text-amber-300">
          {t.trip.warningSafety}
        </p>
        <div className="mt-1 flex justify-end">
          <button
            type="button"
            autoFocus
            onClick={onAware}
            className="h-10 rounded-[var(--radius)] bg-accent px-5 text-sm font-medium text-on-ink hover:opacity-90"
          >
            {t.trip.aware}
          </button>
        </div>
      </div>
    </dialog>
  );
}

/** "Seguindo para a próxima parada?": o carro se afastou da parada em que chegou. */
export function LeaveStopDialog({ t, stopName, onYes, onNo }: { t: Messages; stopName: string; onYes: () => void; onNo: () => void }) {
  const ref = useModal();
  return (
    <dialog ref={ref} aria-labelledby="sair-titulo" onCancel={onNo} className={dialogClass}>
      <div className="flex flex-col gap-3 px-6 pb-5 pt-6">
        <h2 id="sair-titulo" className="text-base font-semibold">
          {t.trip.leaveTitle}
        </h2>
        <p className="text-compact leading-relaxed text-ink-2">{t.trip.leaveBody(stopName)}</p>
        <div className="mt-1 flex flex-row-reverse gap-2">
          <button
            type="button"
            autoFocus
            onClick={onYes}
            className="h-10 flex-1 rounded-[var(--radius)] bg-accent px-4 text-sm font-medium text-on-ink hover:opacity-90"
          >
            {t.trip.leaveYes}
          </button>
          <button
            type="button"
            onClick={onNo}
            className="h-10 flex-1 rounded-[var(--radius)] border border-line-strong px-4 text-sm font-medium hover:bg-hover"
          >
            {t.trip.leaveNo}
          </button>
        </div>
      </div>
    </dialog>
  );
}
