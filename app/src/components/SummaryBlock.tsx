import { useEffect, useState } from "react";
import type { Messages } from "../i18n";
import { arrivalWindows, type PlanResponse } from "../lib/engine";
import { formatDuration, formatKm, formatTime } from "../lib/format";
import { useCompact } from "../lib/use-compact";
import { arrivals, type RouteState } from "../lib/route";
import { AiComment, type AiState } from "./AiComment";
import { Block, type BlockFrame } from "./Block";
import { ClockIcon, LockIcon, PlayIcon, SaveIcon } from "./icons";

interface Props {
  frame?: BlockFrame;
  t: Messages;
  route: RouteState;
  plan: PlanResponse | null;
  calculating: boolean;
  failed: string | null;
  /** Comentário da IA (null = IA desligada ou nada para comentar). */
  ai: AiState | null;
  onAcceptAi: (locks: Record<string, number>, order: string[]) => void;
  /** Começa a acompanhar a viagem pelo GPS. */
  onStartTrip: () => void;
  /** Já há uma viagem em andamento. */
  tripActive: boolean;
  /** Esperando o GPS e o plano do que falta. */
  tripStarting: boolean;
  /** Salva a rota no banco local (computador). */
  onSave: () => void;
  /** A rota aberta já está salva e sem alterações. */
  saved: boolean;
  /** Liga ou desliga "evitar pedágios" (recalcula pelo servidor). */
  onAvoidTolls: (on: boolean) => void;
  /** Minutos para mais e para menos na previsão avisada ao cliente (0 = não mostrar). */
  windowMinutes: number;
}

/** Interruptor pequeno, no mesmo desenho dos outros do app. */
function Toggle({ checked, onToggle, label, hint }: { checked: boolean; onToggle: () => void; label: string; hint: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={onToggle}
      title={hint}
      className="flex w-full items-center justify-between gap-3 rounded-[var(--radius)] py-1 text-left text-compact"
    >
      <span>{label}</span>
      <span className={`relative h-5 w-9 shrink-0 rounded-full transition-colors ${checked ? "bg-accent" : "bg-line-strong"}`}>
        <span aria-hidden="true" className={`absolute left-0.5 top-0.5 size-4 rounded-full bg-white shadow-sm transition-transform ${checked ? "translate-x-4" : ""}`} />
      </span>
    </button>
  );
}

/** Botão só com ícone, discreto. */
const iconButton =
  "grid size-8 shrink-0 place-items-center rounded-[var(--radius)] text-muted hover:bg-hover hover:text-ink disabled:opacity-50";

/**
 * Bloco "Resumo": tempo total, saída e chegada, os horários em cada parada, economia e de onde vêm
 * os dados. No computador o início da viagem é um play discreto ao lado de saída e chegada (a viagem
 * é feita em movimento, então nada de botão grande); no celular continua o botão.
 */
export function SummaryBlock({
  frame,
  t,
  route,
  plan,
  calculating,
  failed,
  ai,
  onAcceptAi,
  onStartTrip,
  tripActive,
  tripStarting,
  onSave,
  saved,
  onAvoidTolls,
  windowMinutes,
}: Props) {
  const compact = useCompact();
  const [windows, setWindows] = useState<[number, number][]>([]);
  const arrivalsKey =
    plan && plan.legSeconds.length >= route.stops.length ? arrivals(plan, route.stops, route.breaks).join(",") : "";
  useEffect(() => {
    if (!arrivalsKey || windowMinutes <= 0) {
      setWindows([]);
      return;
    }
    let alive = true;
    arrivalWindows(arrivalsKey.split(",").map((v) => Math.round(Number(v))), windowMinutes)
      .then((w) => alive && setWindows(w))
      .catch(() => alive && setWindows([]));
    return () => {
      alive = false;
    };
  }, [arrivalsKey, windowMinutes]);
  if (!plan) {
    return (
      <Block id="resumo" frame={frame} title={t.blocks.summary} summary={t.empty.handle}>
        <p className="text-compact text-muted">{calculating ? t.summary.sourceLoading : (failed ?? t.empty.summary)}</p>
        {route.start && (
          <div className="mt-3">
            <Toggle checked={route.avoidTolls} onToggle={() => onAvoidTolls(!route.avoidTolls)} label={t.library.avoidTolls} hint={t.library.avoidTollsHint} />
          </div>
        )}
      </Block>
    );
  }

  const driving = plan.totalSeconds;
  const total = driving + plan.dwellSeconds + plan.breakSeconds;
  const savedMinutes = Math.round((plan.typedSeconds - driving) / 60);
  const meters = plan.streetLegs?.reduce((sum, leg) => sum + leg.meters, 0) ?? null;
  const source = t.summary.sourceNames[plan.source.name] ?? plan.source.label;
  const heading = route.endSame ? t.summary.totalRoundTrip : t.summary.total;
  const stopTimes = plan.legSeconds.length >= route.stops.length ? arrivals(plan, route.stops, route.breaks) : [];
  const averageKmh = meters !== null && driving > 0 ? (meters / driving) * 3.6 : null;

  const play = (
    <button
      type="button"
      disabled={tripStarting}
      onClick={onStartTrip}
      title={tripStarting ? t.library.waitingGps : t.library.play}
      aria-label={tripStarting ? t.library.waitingGps : t.library.play}
      className="grid size-9 shrink-0 place-items-center self-center rounded-full border border-line text-accent hover:border-accent hover:bg-accent/10 disabled:animate-pulse disabled:opacity-60"
    >
      <PlayIcon />
    </button>
  );

  return (
    <Block
      id="resumo"
      frame={frame}
      title={t.blocks.summary}
      summary={`${formatDuration(total)} · ${t.common.stops(route.stops.length)} · ${t.summary.arrivesAt(formatTime(new Date(plan.arriveAtMs)))}`}
    >
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p className="tabular text-display font-medium leading-none">{formatDuration(total)}</p>
          <p className="mt-1 text-xs text-muted">{heading}</p>
          {(plan.dwellSeconds > 0 || plan.breakSeconds > 0) && (
            <p className="mt-0.5 text-xs text-muted">
              {[
                t.summary.parts.driving(formatDuration(driving)),
                plan.dwellSeconds > 0 ? t.summary.parts.atStops(formatDuration(plan.dwellSeconds)) : null,
                plan.breakSeconds > 0 ? t.summary.parts.resting(formatDuration(plan.breakSeconds)) : null,
              ]
                .filter(Boolean)
                .join(" + ")}
            </p>
          )}
        </div>
        {!compact && (
          <button type="button" onClick={onSave} title={t.library.save} aria-label={t.library.save} className={`${iconButton} ${saved ? "text-accent" : ""}`}>
            <SaveIcon />
          </button>
        )}
      </div>

      <div className={`mt-3 grid divide-x divide-line rounded-[var(--radius)] border border-line ${compact || tripActive ? "grid-cols-2" : "grid-cols-[1fr_1fr_auto]"}`}>
        <div className="px-3 py-2">
          <p className="text-2xs text-muted">{t.summary.departure}</p>
          <p className="tabular text-md font-medium">{formatTime(new Date(plan.departAtMs))}</p>
        </div>
        <div className="px-3 py-2">
          <p className="text-2xs text-muted">{t.summary.arrival}</p>
          <p className="tabular text-md font-medium">{formatTime(new Date(plan.arriveAtMs))}</p>
        </div>
        {!compact && !tripActive && <div className="flex items-center px-2">{play}</div>}
      </div>

      {/* Horários em cada parada */}
      {stopTimes.length > 0 && (
        <ol aria-label={t.library.stopTimes} className="mt-3 flex flex-col gap-0.5 text-compact">
          {route.stops.map((stop, i) => (
            <li key={stop.id} className="rounded-[var(--radius)] px-1 py-0.5">
              <div className="flex items-center gap-2">
              <span className="tabular grid size-5 shrink-0 place-items-center rounded-full bg-accent text-2xs font-semibold text-white">{i + 1}</span>
              <span className="min-w-0 flex-1 truncate" title={stop.label}>
                {stop.label}
              </span>
              {route.locks[stop.id] !== undefined && (
                <span className="shrink-0 text-amber-700 dark:text-amber-300" title={t.stops.lockedTitle}>
                  <LockIcon locked />
                </span>
              )}
              {stop.dwellMinutes > 0 && (
                <span className="tabular inline-flex shrink-0 items-center gap-0.5 text-2xs text-muted" title={t.stops.stays(formatDuration(stop.dwellMinutes * 60))}>
                  <ClockIcon />
                  {stop.dwellMinutes}
                </span>
              )}
              <span className="tabular shrink-0 font-medium">{formatTime(new Date(stopTimes[i]))}</span>
              </div>
              {windows[i] && (
                <p className="tabular pl-7 text-right text-2xs text-muted">
                  {t.summary.windowBetween(formatTime(new Date(windows[i][0])), formatTime(new Date(windows[i][1])))}
                </p>
              )}
            </li>
          ))}
          {stopTimes.length < plan.legSeconds.length && (
            <li className="flex items-center gap-2 px-1 py-0.5 text-muted">
              <span className="size-5 shrink-0" />
              <span className="min-w-0 flex-1 truncate">{route.endSame ? t.breaks.backName : (route.end?.label ?? t.breaks.endName)}</span>
              <span className="tabular shrink-0">{formatTime(new Date(plan.arriveAtMs))}</span>
            </li>
          )}
        </ol>
      )}
      {windows.length > 0 && <p className="mt-1 px-1 text-2xs text-faint">{t.summary.windowCaption(windowMinutes)}</p>}

      <div className="mt-3 space-y-1 text-compact">
        {meters !== null && (
          <p className="tabular text-muted">
            {t.summary.distance}: {formatKm(meters)}
            {averageKmh !== null && ` · ${Math.round(averageKmh)} km/h`}
          </p>
        )}
        {route.stops.length > 1 &&
          (savedMinutes >= 1 ? (
            <p>
              {t.summary.typed(formatDuration(plan.typedSeconds))}{" "}
              <span className="font-medium text-emerald-600 dark:text-emerald-400">{t.summary.saved(savedMinutes)}</span>
            </p>
          ) : (
            <p className="text-muted">{t.summary.notFaster}</p>
          ))}
        {plan.lockedCount > 0 && <p className="text-muted">{t.summary.locked(plan.lockedCount)}</p>}
        <p className="text-xs text-muted">
          {t.summary.source}: {source}
        </p>
        <p className="text-xs text-muted">
          {t.summary.order}: {plan.exact ? t.summary.exact + t.summary.best : t.summary.approximate}
          {plan.lockedCount > 0 ? t.summary.respectingLocks : ""}
        </p>
        {plan.arrival && !plan.arrival.converged && <p className="text-xs text-amber-600">{t.summary.unstable}</p>}
        {calculating && <p className="text-xs text-muted">{t.summary.sourceLoading}</p>}
      </div>

      <div className="mt-2 border-t border-line pt-2">
        <Toggle checked={route.avoidTolls} onToggle={() => onAvoidTolls(!route.avoidTolls)} label={t.library.avoidTolls} hint={t.library.avoidTollsHint} />
      </div>

      {compact && !tripActive && (
        <button
          type="button"
          disabled={tripStarting}
          onClick={onStartTrip}
          className="mt-3 h-10 w-full rounded-[var(--radius)] bg-accent text-compact font-medium text-on-ink hover:opacity-90 disabled:opacity-60"
        >
          {tripStarting ? t.trip.waitingGps : t.trip.start}
        </button>
      )}
      {ai && <AiComment t={t} state={ai} currentSignature={route.stops.map((s) => s.id).join("|")} onAccept={onAcceptAi} />}
    </Block>
  );
}
