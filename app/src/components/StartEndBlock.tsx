import type { Messages } from "../i18n";
import type { LatLng, Suggestion } from "../lib/engine";
import { formatTime, toLocalInputValue } from "../lib/format";
import type { RouteState, TimeMode } from "../lib/route";
import { Block, type BlockFrame } from "./Block";
import { LocateIcon } from "./icons";
import { PlaceField } from "./PlaceField";

interface Props {
  frame?: BlockFrame;
  t: Messages;
  route: RouteState;
  busy: "start" | "end" | null;
  /** Qual campo está pegando a localização do aparelho. */
  locating: "start" | "end" | null;
  onLocate: (target: "start" | "end") => void;
  suggestionsEnabled: boolean;
  near: LatLng | null;
  onSubmit: (target: "start" | "end", text: string) => void;
  onPick: (target: "start" | "end", s: Suggestion) => void;
  onToggleSame: () => void;
  onTimeMode: (mode: TimeMode) => void;
  /** No "Chegar até": a parada cuja chegada cai na hora marcada (null = o fim da rota). */
  onArriveStop: (id: string | null) => void;
  onDateTime: (value: string) => void;
}

/** Bloco "Início e fim": campos, ida e volta e horário (igual ao do site). */
export function StartEndBlock({
  frame,
  t,
  route,
  busy,
  locating,
  onLocate,
  suggestionsEnabled,
  near,
  onSubmit,
  onPick,
  onToggleSame,
  onTimeMode,
  onArriveStop,
  onDateTime,
}: Props) {
  const { start, end, endSame } = route;
  const summary = !start
    ? t.empty.startSummary
    : endSame
      ? t.startEnd.roundTrip(start.label)
      : end
        ? t.startEnd.toEnd(start.label, end.label)
        : t.startEnd.endsAtLastStop(start.label);
  const field = (target: "start" | "end") => ({
    suggestionsLabel: t.field.suggestions,
    busyText: t.field.searching,
    suggestionsEnabled,
    near,
    confirmLabel: t.mobile.confirmPlace,
    busy: busy === target,
    onSubmit: (text: string) => onSubmit(target, text),
    onPick: (s: Suggestion) => onPick(target, s),
    trailing: (
      <button
        type="button"
        onClick={() => onLocate(target)}
        disabled={locating !== null}
        aria-label={locating === target ? t.gps.locating : t.gps.use}
        title={t.gps.use}
        className="grid h-10 w-10 shrink-0 place-items-center rounded-[var(--radius)] border border-line text-ink-2 hover:border-line-strong hover:bg-hover hover:text-accent disabled:cursor-wait disabled:opacity-60"
      >
        <LocateIcon busy={locating === target} />
      </button>
    ),
  });

  return (
    <Block id="inicio" frame={frame} title={t.blocks.start} summary={summary}>
      <div className="space-y-3">
        <div>
          <label htmlFor="campo-inicio" className="mb-1 block text-xs text-muted">
            {t.startEnd.start}
          </label>
          <PlaceField id="campo-inicio" value={start?.label ?? ""} placeholder={t.startEnd.placeholder} {...field("start")} />
        </div>

        <button
          type="button"
          role="switch"
          aria-checked={endSame}
          onClick={onToggleSame}
          className="flex w-full items-center justify-between gap-3 text-left text-compact"
        >
          <span>{t.startEnd.sameEnd}</span>
          <span
            className={`relative h-6 w-10 shrink-0 rounded-full transition-colors ${endSame ? "bg-accent" : "bg-line-strong"}`}
          >
            <span
              className={`absolute top-0.5 size-5 rounded-full bg-white shadow transition-[left] ${endSame ? "left-[18px]" : "left-0.5"}`}
            />
          </span>
        </button>

        {!endSame && (
          <div>
            <label htmlFor="campo-fim" className="mb-1 block text-xs text-muted">
              {t.startEnd.end}
            </label>
            <PlaceField id="campo-fim" value={end?.label ?? ""} placeholder={t.startEnd.endPlaceholder} {...field("end")} />
          </div>
        )}

        <div>
          <span className="mb-1 block text-xs text-muted">{t.startEnd.schedule}</span>
          <div role="group" className="grid grid-cols-2 rounded-[var(--radius)] bg-sunken p-0.5">
            {(["depart", "arrive"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                aria-pressed={route.timeMode === mode}
                onClick={() => onTimeMode(mode)}
                className={`h-8 rounded-[6px] text-compact ${
                  route.timeMode === mode ? "bg-surface font-medium shadow-sm" : "text-muted hover:text-ink"
                }`}
              >
                {mode === "depart" ? t.startEnd.depart : t.startEnd.arrive}
              </button>
            ))}
          </div>
          <div className="mt-2 flex gap-2">
            <input
              type="datetime-local"
              aria-label={t.startEnd.dateTime}
              value={route.dateTime || toLocalInputValue(new Date())}
              onChange={(e) => onDateTime(e.target.value)}
              className="tabular h-10 min-w-0 flex-1 rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm outline-none focus:border-accent"
            />
            <button
              type="button"
              disabled={!route.dateTime}
              onClick={() => onDateTime("")}
              className="h-10 rounded-[var(--radius)] border border-line px-3 text-compact text-muted enabled:hover:bg-hover disabled:opacity-50"
            >
              {t.startEnd.now}
            </button>
          </div>
          {route.timeMode === "arrive" && route.stops.length > 0 && (
            <label className="mt-2 flex flex-col gap-1 text-xs font-medium text-ink-2">
              {t.startEnd.arriveAtLabel}
              <select
                value={route.stops.some((s) => s.id === route.arriveAtStop) ? (route.arriveAtStop ?? "") : ""}
                onChange={(e) => onArriveStop(e.target.value || null)}
                className="h-10 w-full rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm font-normal text-ink outline-none hover:border-line-strong focus:border-accent"
              >
                <option value="">{t.startEnd.arriveAtEnd}</option>
                {route.stops.map((stop, i) => (
                  <option key={stop.id} value={stop.id}>
                    {t.startEnd.arriveAtStop(i + 1, stop.label)}
                  </option>
                ))}
              </select>
            </label>
          )}
          {route.dateTime === "" && (
            <p className="mt-1 text-xs text-faint">
              {t.startEnd.now}: {formatTime(new Date())}
            </p>
          )}
        </div>
      </div>
    </Block>
  );
}
