import { useEffect, useId, useRef, useState } from "react";
import type { Messages } from "../i18n";
import { formatDuration } from "../lib/format";
import { CupIcon } from "./icons";

export interface LegOption {
  /** Trecho (quantas paradas vêm antes). */
  value: number;
  label: string;
  /** Já tem uma pausa (duas pausas não podem ficar juntas). */
  disabled: boolean;
}

export const DEFAULT_BREAK_MINUTES = 15;
export const BREAK_OPTIONS = [5, 10, 15, 20, 30, 45, 60, 90, 120];

interface Props {
  t: Messages;
  options: LegOption[];
  onConfirm: (minutes: number, after: number) => void;
  onCancel: () => void;
}

/**
 * Nova pausa para descanso: quanto tempo e em que trecho. Montado só quando
 * abre, então o estado começa do zero a cada vez.
 */
export function BreakDialog({ t, options, onConfirm, onCancel }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const confirmed = useRef(false);
  const durationId = useId();
  const legId = useId();
  const [minutes, setMinutes] = useState(DEFAULT_BREAK_MINUTES);
  // Sugere o trecho livre do meio da rota (descanso costuma ser no meio do caminho).
  const free = options.filter((o) => !o.disabled);
  const [after, setAfter] = useState(() => free[Math.floor((free.length - 1) / 2)]?.value ?? 0);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  const field = "h-10 w-full rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm outline-none focus:border-accent";

  return (
    <dialog
      ref={ref}
      aria-labelledby="pausa-titulo"
      onClose={() => {
        if (!confirmed.current) onCancel();
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) ref.current?.close();
      }}
      className="m-auto w-[min(30rem,calc(100vw-2rem))] rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50"
    >
      <form
        method="dialog"
        className="flex flex-col gap-4 px-6 pb-5 pt-6"
        onSubmit={(e) => {
          e.preventDefault();
          confirmed.current = true;
          onConfirm(minutes, after);
          ref.current?.close();
        }}
      >
        <div className="flex items-center gap-3">
          <span className="grid size-10 shrink-0 place-items-center rounded-full bg-amber-500/15 text-amber-700 dark:text-amber-300">
            <CupIcon />
          </span>
          <h2 id="pausa-titulo" className="text-md font-semibold">
            {t.breaks.dialogTitle}
          </h2>
        </div>

        <div className="flex flex-col gap-1.5">
          <label htmlFor={durationId} className="text-sm font-medium">
            {t.breaks.howLong}
          </label>
          <select id={durationId} value={minutes} onChange={(e) => setMinutes(Number(e.target.value))} className={field} autoFocus>
            {BREAK_OPTIONS.map((m) => (
              <option key={m} value={m}>
                {formatDuration(m * 60)}
              </option>
            ))}
          </select>
        </div>

        <div className="flex flex-col gap-1.5">
          <label htmlFor={legId} className="text-sm font-medium">
            {t.breaks.where}
          </label>
          <select id={legId} value={after} onChange={(e) => setAfter(Number(e.target.value))} className={field}>
            {options.map((o) => (
              <option key={o.value} value={o.value} disabled={o.disabled}>
                {o.disabled ? t.breaks.taken(o.label) : o.label}
              </option>
            ))}
          </select>
        </div>

        <p className="rounded-[var(--radius)] bg-sunken px-3 py-2 text-xs leading-relaxed text-ink-2">{t.breaks.note}</p>

        <div className="flex gap-2">
          <button
            type="button"
            onClick={() => ref.current?.close()}
            className="h-10 flex-1 rounded-[var(--radius)] border border-line-strong text-sm font-medium text-ink-2 hover:bg-hover"
          >
            {t.breaks.cancel}
          </button>
          <button
            type="submit"
            disabled={free.length === 0}
            className="h-10 flex-1 rounded-[var(--radius)] bg-ink text-sm font-semibold text-on-ink hover:opacity-85 disabled:opacity-50"
          >
            {t.breaks.add}
          </button>
        </div>
      </form>
    </dialog>
  );
}
