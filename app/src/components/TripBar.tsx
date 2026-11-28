import { useState } from "react";
import { useCompact } from "../lib/use-compact";
import type { Messages } from "../i18n";
import { formatDuration, formatKm, formatTime } from "../lib/format";
import { SIM_SPEEDS_KMH } from "../lib/trip-sim";
import type { TripState } from "../lib/use-trip";
import { CheckIcon, SpinnerIcon } from "./icons";

interface Props {
  t: Messages;
  trip: TripState;
  /** Nome de cada local da rota, por id. */
  labels: ReadonlyMap<string, string>;
  /** Nome da parada recém-concluída: por alguns segundos o cartão mostra "Parada concluída" no lugar das informações. */
  achieved: string | null;
  /** No celular, com a gaveta expandida, o cartão reduz a altura para não encobri-la. */
  minimized?: boolean;
  onPause: () => void;
  onResume: () => void;
  onEnd: () => void;
  /** Muda a velocidade do carro de teste. */
  onSpeed: (kmh: number) => void;
}

/** Um número da faixa. No celular, grande como nos aplicativos de navegação (lido de longe, no carro). */
function Cell({ label, value, big }: { label: string; value: string; big: boolean }) {
  return (
    <div className="min-w-0 flex-auto">
      <p className={`truncate text-muted ${big ? "text-xs" : "text-2xs"}`}>{label}</p>
      <p className={`tabular truncate font-semibold ${big ? "text-2xl font-bold leading-tight" : "text-md"}`}>{value}</p>
    </div>
  );
}

/**
 * Faixa da viagem em andamento. Três telas, que se alternam ao tocar: a próxima
 * parada, os totais até o fim e a velocidade. Embaixo, pausar e encerrar.
 */
export function TripBar({ t, trip, labels, achieved, minimized = false, onPause, onResume, onEnd, onSpeed }: Props) {
  const { update } = trip;
  const [view, setView] = useState(0);
  const compact = useCompact();
  const compactShort = compact && minimized;
  const bigCells = compact && !compactShort;
  const status = update?.status ?? "running";
  const target = update?.targetId ? (labels.get(update.targetId) ?? "") : "";
  const arrivedLabel = trip.arrivedId ? (labels.get(trip.arrivedId) ?? "") : "";
  const recalculating = trip.rerouting || Boolean(update?.offRoute);
  const recalcLabel = trip.rerouting ? t.trip.updating : t.trip.rerouting;
  const now = Date.now();

  const title =
    status === "paused"
      ? t.trip.paused
      : status === "arrived"
        ? t.trip.arrived(arrivedLabel)
        : compactShort && recalculating
          ? recalcLabel
          : t.trip.running;

  const screen = () => {
    if (!update) return <p className="text-compact text-muted">{t.trip.waitingGps}</p>;
    if (view === 0) {
      return (
        <>
          {target && (
            <p className={`truncate font-medium ${compactShort ? "mb-0.5 text-compact font-semibold" : compact ? "mb-1 text-lg font-semibold" : "mb-1 text-compact"}`}>
              <span className="text-muted">{t.trip.next}: </span>
              {target}
            </p>
          )}
          <div className={compactShort ? "flex gap-2.5" : "flex gap-3"}>
            <Cell big={bigCells} label={t.trip.headerArrival} value={formatTime(new Date(now + update.targetSeconds * 1000))} />
            <Cell big={bigCells} label={t.trip.headerTime} value={formatDuration(update.targetSeconds)} />
            <Cell big={bigCells} label={t.trip.headerDistance} value={formatKm(update.targetMeters)} />
          </div>
        </>
      );
    }
    if (view === 1) {
      return (
        <div className={compactShort ? "flex gap-2.5" : "flex gap-3"}>
          <Cell big={bigCells} label={t.trip.headerEndArrival} value={formatTime(new Date(now + update.remainingSeconds * 1000))} />
          <Cell big={bigCells} label={t.trip.headerTotalTime} value={formatDuration(update.remainingSeconds)} />
          <Cell big={bigCells} label={t.trip.headerTotalDistance} value={formatKm(update.remainingMeters)} />
        </div>
      );
    }
    const average = update.elapsedSeconds > 60 ? (update.traveledMeters / update.elapsedSeconds) * 3.6 : null;
    return (
      <div className={compactShort ? "flex gap-2.5" : "flex gap-3"}>
        <Cell big={bigCells} label={t.trip.headerSpeed} value={update.speedKmh === null ? "—" : `${Math.round(update.speedKmh)} km/h`} />
        <Cell big={bigCells} label={t.trip.headerAverage} value={average === null ? "—" : `${Math.round(average)} km/h`} />
        <Cell big={bigCells} label={t.trip.headerReroutes} value={String(update.reroutes)} />
      </div>
    );
  };

  return (
    <section
      aria-label={t.trip.running}
      className={`pointer-events-auto absolute z-20 transition-all duration-200 ${
        compactShort
          ? "left-4 right-4 top-[4.25rem]"
          : compact
            ? "left-4 right-4 top-[5rem]"
            : "left-1/2 top-4 w-[min(32rem,calc(100%-2rem))] -translate-x-1/2"
      }`}
    >
      <div
        className={`glass rounded-[var(--radius-lg)] border border-line shadow-panel transition-all duration-200 ${
          compactShort ? "px-3.5 py-2" : compact ? "px-4 py-3.5" : "px-4 py-3"
        }`}
      >
        {achieved ? (
          // Parada concluída: troca as informações da viagem por alguns segundos.
          <div role="status" aria-live="polite" className="flex items-center gap-3">
            <span
              aria-hidden="true"
              className={`grid shrink-0 place-items-center rounded-full bg-emerald-500 text-white ${compact ? "size-10" : "size-9"} [&_svg]:size-5`}
            >
              <CheckIcon />
            </span>
            <div className="min-w-0">
              <p className="text-xs font-medium text-emerald-700 dark:text-emerald-300">{t.trip.stopDone}</p>
              <p className={`truncate font-semibold ${compact ? "text-lg" : "text-md"}`}>{achieved}</p>
            </div>
          </div>
        ) : (
        <button
          type="button"
          title={t.trip.headerHint}
          aria-label={t.trip.headerHint}
          onClick={() => setView((v) => (v + 1) % 3)}
          className="block w-full text-left"
        >
          <p
            className={`flex items-center gap-2 font-medium ${
              compactShort ? "mb-0.5 text-xs" : compact ? "mb-1 text-sm" : "mb-1 text-xs"
            } ${recalculating && compactShort ? "text-amber-700 dark:text-amber-300" : "text-accent"}`}
          >
            {recalculating ? (
              <SpinnerIcon className="size-3.5 shrink-0 animate-spin text-amber-600 dark:text-amber-400" />
            ) : (
              <span
                aria-hidden="true"
                className={`size-2 shrink-0 rounded-full ${status === "paused" ? "bg-faint" : "animate-pulse bg-emerald-500"}`}
              />
            )}
            <span className="truncate">{title}</span>
            {trip.simulated && (
              <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-2xs font-semibold uppercase text-amber-800 dark:text-amber-300">
                {t.trip.testTag}
              </span>
            )}
            <span className="ml-auto flex shrink-0 gap-1" aria-hidden="true">
              {[0, 1, 2].map((i) => (
                <span key={i} className={`rounded-full ${compact && !compactShort ? "size-2" : "size-1.5"} ${i === view ? "bg-accent" : "bg-line-strong"}`} />
              ))}
            </span>
          </p>
          {screen()}
        </button>
        )}

        {!achieved && status === "arrived" && !compactShort && <p className="mt-1 text-xs text-muted">{t.trip.arrivedHint}</p>}
        {!achieved && recalculating && !compactShort && (
          <div
            role="status"
            aria-live="polite"
            className="mt-2 flex items-center gap-2 rounded-[var(--radius)] border border-amber-500/35 bg-amber-500/12 px-2.5 py-1.5 text-xs font-medium text-amber-800 dark:text-amber-200"
          >
            <SpinnerIcon className="size-4 shrink-0 animate-spin" />
            <span className="truncate">{recalcLabel}</span>
          </div>
        )}

        <div className={`flex items-center gap-2 ${compactShort ? "mt-1.5" : "mt-2"}`}>
          {trip.simulated && (
            <label className="flex items-center gap-1.5 text-xs text-muted">
              {t.trip.testSpeed}
              <select
                value={trip.speedKmh}
                onChange={(e) => onSpeed(Number(e.target.value))}
                className={`tabular rounded-[var(--radius)] border border-line bg-surface-2 px-1.5 text-xs text-ink ${compactShort ? "h-7" : "h-8"}`}
              >
                {SIM_SPEEDS_KMH.map((kmh) => (
                  <option key={kmh} value={kmh}>
                    {kmh} km/h
                  </option>
                ))}
              </select>
            </label>
          )}
          <div className="ml-auto flex shrink-0 gap-2">
            <button
              type="button"
              onClick={status === "paused" || status === "arrived" ? onResume : onPause}
              className={`rounded-[var(--radius)] border border-line-strong font-medium hover:bg-hover ${
                compactShort ? "h-8 px-3 text-xs" : compact ? "h-12 px-4 text-base" : "h-9 px-3 text-compact"
              }`}
            >
              {status === "paused" ? t.trip.resume : status === "arrived" ? t.trip.next : t.trip.pause}
            </button>
            <button
              type="button"
              onClick={onEnd}
              className={`rounded-[var(--radius)] bg-ink font-medium text-on-ink hover:opacity-90 ${
                compactShort ? "h-8 px-3 text-xs" : compact ? "h-12 px-4 text-base" : "h-9 px-3 text-compact"
              }`}
            >
              {t.trip.end}
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
