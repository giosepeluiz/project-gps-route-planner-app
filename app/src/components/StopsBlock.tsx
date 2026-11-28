import { useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import type { Messages } from "../i18n";
import type { LatLng, PlanResponse, Suggestion } from "../lib/engine";
import { formatDuration, formatTime } from "../lib/format";
import { legColor } from "../lib/leg-colors";
import { APPROX_FROM, MAX_STOPS, arrivals, hasFinalLeg, rowsOf, type RouteState } from "../lib/route";
import { Block, type BlockFrame } from "./Block";
import { DwellPicker } from "./DwellPicker";
import { ClockIcon, CloseIcon, CupIcon, FlagIcon, GripIcon, LockIcon } from "./icons";
import { PlaceField } from "./PlaceField";

interface Props {
  frame?: BlockFrame;
  t: Messages;
  route: RouteState;
  plan: PlanResponse | null;
  busyAdd: boolean;
  suggestionsEnabled: boolean;
  near: LatLng | null;
  onAdd: (text: string) => void;
  onPick: (s: Suggestion) => void;
  onRemove: (id: string) => void;
  onToggleLock: (id: string) => void;
  onToggleDone: (id: string) => void;
  onDwell: (id: string, minutes: number) => void;
  /** Hora de chegada (hh:mm) nesta parada, ou null para tirar. O resto da rota é replanejado. */
  onArriveAt: (id: string, time: string | null) => void;
  /** Arrastou a linha `from` (parada ou pausa) para `to`. */
  onMoveRow: (from: number, to: number) => void;
  onBreakMinutes: (id: string, minutes: number) => void;
  onRemoveBreak: (id: string) => void;
  onAddBreak: () => void;
  /** Renomeia a parada (só o nome mostrado; o lugar não muda). */
  onRename: (id: string, label: string) => void;
  /** Viagem em andamento: as paradas ficam travadas; só a pessoa muda a ordem, arrastando. */
  tripActive?: boolean;
}

/** Botão só com ícone, do tamanho dos da lista do site. */
const iconButton = "grid h-8 w-7 shrink-0 place-items-center rounded-[var(--radius)]";

function Tick({ className }: { className: string }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 20 20" className={className} fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M5 10.5l3.2 3L15 7" />
    </svg>
  );
}

/** Dois toques seguidos (tempo e distância máximos). */
const DOUBLE_TAP_MS = 350;
const DOUBLE_TAP_PX = 24;

/**
 * Nome da parada: ao passar o mouse aparece um contorno pontilhado; dois cliques (ou dois toques
 * no celular) abrem a edição; Enter ou sair do campo guarda, Esc cancela. Nome vazio não vale.
 */
function EditableName({
  name,
  hint,
  inputLabel,
  struck,
  onRename,
}: {
  name: string;
  hint: string;
  inputLabel: string;
  struck: boolean;
  onRename: (label: string) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(name);
  const lastTap = useRef({ at: 0, x: 0, y: 0 });
  const begin = () => {
    setText(name);
    setEditing(true);
  };
  const finish = (save: boolean) => {
    setEditing(false);
    const value = text.trim().slice(0, 120);
    if (save && value && value !== name) onRename(value);
  };

  if (editing) {
    return (
      <input
        autoFocus
        value={text}
        maxLength={120}
        aria-label={inputLabel}
        onFocus={(e) => e.currentTarget.select()}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => finish(true)}
        onKeyDown={(e) => {
          if (e.key === "Enter") finish(true);
          else if (e.key === "Escape") finish(false);
        }}
        className="h-7 w-full rounded-[var(--radius)] border border-accent bg-surface px-1.5 text-compact font-medium text-ink outline-none"
      />
    );
  }
  return (
    <p
      role="button"
      tabIndex={0}
      title={hint}
      aria-label={`${name}. ${hint}`}
      onDoubleClick={begin}
      onKeyDown={(e) => {
        if (e.key === "F2") begin();
      }}
      onPointerUp={(e) => {
        if (e.pointerType !== "touch") return;
        const last = lastTap.current;
        const now = e.timeStamp;
        if (now - last.at < DOUBLE_TAP_MS && Math.hypot(e.clientX - last.x, e.clientY - last.y) < DOUBLE_TAP_PX) {
          lastTap.current = { at: 0, x: 0, y: 0 };
          begin();
        } else {
          lastTap.current = { at: now, x: e.clientX, y: e.clientY };
        }
      }}
      className={`cursor-text touch-manipulation truncate rounded-[4px] text-compact font-medium outline outline-1 outline-offset-2 outline-transparent hover:outline-dashed hover:outline-line-strong focus:outline-dashed focus:outline-line-strong ${
        struck ? "text-faint line-through" : ""
      }`}
    >
      {name}
    </p>
  );
}

/** Bloco "Paradas": lista na ordem otimizada, com arrasto, relógio, bandeira de chegada, cadeado e pausas. */
export function StopsBlock({
  frame,
  t,
  route,
  plan,
  busyAdd,
  suggestionsEnabled,
  near,
  onAdd,
  onPick,
  onRemove,
  onToggleLock,
  onToggleDone,
  onDwell,
  onArriveAt,
  onMoveRow,
  onBreakMinutes,
  onRemoveBreak,
  onAddBreak,
  onRename,
  tripActive = false,
}: Props) {
  const { stops, breaks } = route;
  const rows = rowsOf(stops, breaks);
  const times = plan && plan.legSeconds.length >= stops.length ? arrivals(plan, stops, breaks) : null;
  const done = new Set(route.done);
  const summary = stops.length === 0 ? t.stops.empty : t.common.stops(stops.length);
  const legCount = stops.length + (hasFinalLeg(route) ? 1 : 0);
  const canAddBreak = route.start !== null && legCount > 0 && breaks.length < legCount;
  // Parada com hora de chegada marcada (modo "Chegar até" numa parada).
  const arriveAtStop =
    route.timeMode === "arrive" && route.dateTime && route.arriveAtStop && stops.some((s) => s.id === route.arriveAtStop)
      ? route.arriveAtStop
      : null;
  const arriveTime = route.dateTime.slice(11, 16);

  /** Parada ou pausa com o seletor de tempo aberto. */
  const [editing, setEditing] = useState<string | null>(null);
  /** Parada com o campo de hora de chegada aberto. */
  const [arriveEditing, setArriveEditing] = useState<string | null>(null);

  // ---------- Arrasto (ponteiro: funciona com mouse e toque, sem o arrastar-e-soltar do navegador) ----------
  const listRef = useRef<HTMLOListElement>(null);
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);

  const rowUnder = (clientY: number): number => {
    const items = Array.from(listRef.current?.children ?? []) as HTMLElement[];
    for (let i = 0; i < items.length; i++) {
      if (clientY < items[i].getBoundingClientRect().bottom) return i;
    }
    return Math.max(0, items.length - 1);
  };
  const startDrag = (e: ReactPointerEvent<HTMLElement>, from: number) => {
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    setDrag({ from, to: from });
  };
  const moveDrag = (e: ReactPointerEvent<HTMLElement>) => {
    if (drag) setDrag({ from: drag.from, to: rowUnder(e.clientY) });
  };
  const endDrag = () => {
    if (drag && drag.from !== drag.to) onMoveRow(drag.from, drag.to);
    setDrag(null);
  };
  const keyMove = (key: string, index: number) => {
    if (key === "ArrowUp" && index > 0) onMoveRow(index, index - 1);
    else if (key === "ArrowDown" && index < rows.length - 1) onMoveRow(index, index + 1);
  };

  const handle = (index: number, label: string) => (
    <button
      type="button"
      aria-label={label}
      title={t.stops.dragTitle}
      onPointerDown={(e) => startDrag(e, index)}
      onPointerMove={moveDrag}
      onPointerUp={endDrag}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={(e) => {
        if (e.key === "ArrowUp" || e.key === "ArrowDown") {
          e.preventDefault();
          keyMove(e.key, index);
        }
      }}
      className="grid size-6 shrink-0 cursor-grab touch-none place-items-center rounded text-faint hover:text-ink active:cursor-grabbing"
    >
      <GripIcon />
    </button>
  );

  const rowClass = (index: number) => {
    const base = "rounded-[var(--radius)] py-1.5 pl-0.5 pr-1 hover:bg-hover";
    if (!drag) return base;
    if (drag.from === index) return `${base} opacity-50`;
    if (drag.to === index) {
      return `${base} ${drag.to > drag.from ? "shadow-[0_2px_0_0_var(--accent)]" : "shadow-[0_-2px_0_0_var(--accent)]"}`;
    }
    return base;
  };

  return (
    <Block id="paradas" frame={frame} title={t.blocks.stops(stops.length, MAX_STOPS)} summary={summary} fill>
      <p className="mb-3 text-xs leading-relaxed text-muted">{t.stops.hint}</p>

      {rows.length === 0 ? (
        <p className="mb-3 rounded-[var(--radius)] bg-sunken px-3 py-2 text-compact text-muted">{t.stops.empty}</p>
      ) : (
        <ol ref={listRef} className="mb-3 min-h-0 flex-1 space-y-1 overflow-y-auto pr-1 [scrollbar-width:thin]">
          {rows.map((row, index) => {
            if (row.kind === "break") {
              const { brk } = row;
              const isEditing = editing === brk.id;
              return (
                <li key={brk.id} className={`${rowClass(index)} border border-dashed border-line-strong bg-sunken/60`}>
                  <div className="flex items-center gap-1.5">
                    {handle(index, t.breaks.dragAria)}
                    <span className="grid size-6 shrink-0 place-items-center rounded-full bg-amber-500/15 text-amber-700 dark:text-amber-300">
                      <CupIcon />
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-compact font-medium">{t.breaks.label}</p>
                      <p className="tabular truncate text-xs text-muted">{t.breaks.meta(formatDuration(brk.minutes * 60))}</p>
                    </div>
                    <button
                      type="button"
                      aria-expanded={isEditing}
                      aria-label={t.breaks.changeTime(formatDuration(brk.minutes * 60))}
                      title={t.breaks.timeTitle}
                      onClick={() => setEditing(isEditing ? null : brk.id)}
                      className={`${iconButton} ${isEditing ? "bg-sunken text-ink" : "text-accent hover:bg-hover"}`}
                    >
                      <ClockIcon />
                    </button>
                    <span title={t.breaks.lockedTitle} className={`${iconButton} text-amber-700 dark:text-amber-300`}>
                      <LockIcon locked />
                    </span>
                    <button
                      type="button"
                      aria-label={t.breaks.remove}
                      onClick={() => onRemoveBreak(brk.id)}
                      className={`${iconButton} text-muted hover:bg-hover hover:text-red-700 dark:hover:text-red-400`}
                    >
                      <CloseIcon />
                    </button>
                  </div>
                  {isEditing && (
                    <div className="mb-1 ml-[3.25rem] mr-1 mt-1.5">
                      <DwellPicker
                        t={t}
                        label={t.breaks.timeTitle}
                        value={brk.minutes}
                        autoFocus
                        noZero
                        onChange={(minutes) => onBreakMinutes(brk.id, minutes)}
                      />
                    </div>
                  )}
                </li>
              );
            }

            const { stop, index: i } = row;
            const isDone = done.has(stop.id);
            const locked = route.locks[stop.id] !== undefined;
            const isEditing = editing === stop.id;
            const isArriveEditing = arriveEditing === stop.id;
            const isArriveStop = arriveAtStop === stop.id;
            const seconds = plan ? (plan.legSeconds[i] ?? 0) : null;
            return (
              <li key={stop.id} className={rowClass(index)}>
                <div className="flex items-center gap-1.5">
                  {handle(index, t.stops.dragAria(stop.label))}
                  {/* O número é o botão de concluir: concluída, vira um visto cinza. */}
                  <button
                    type="button"
                    title={isDone ? t.stops.doneTitle : t.stops.markDoneTitle}
                    aria-label={isDone ? t.stops.undoDone(stop.label) : t.stops.markDone(stop.label)}
                    aria-pressed={isDone}
                    onClick={() => onToggleDone(stop.id)}
                    className={`tabular group/done grid size-6 shrink-0 place-items-center rounded-full text-2xs font-semibold text-white ${
                      isDone ? "bg-faint" : "bg-accent"
                    }`}
                  >
                    {isDone ? (
                      <Tick className="size-3.5" />
                    ) : (
                      <>
                        <span className="group-hover/done:hidden">{i + 1}</span>
                        <Tick className="hidden size-3.5 group-hover/done:block" />
                      </>
                    )}
                  </button>
                  <div className="min-w-0 flex-1">
                    <EditableName
                      name={stop.label}
                      hint={t.mobile.renameHint}
                      inputLabel={t.mobile.renameAria(stop.label)}
                      struck={isDone}
                      onRename={(label) => onRename(stop.id, label)}
                    />
                    <p className={`tabular flex items-center gap-1.5 truncate whitespace-nowrap text-xs ${isDone ? "text-faint" : "text-muted"}`}>
                      <span aria-hidden="true" className="h-1.5 w-4 shrink-0 rounded-full" style={{ background: legColor(i) }} />
                      <span className="truncate">
                        {seconds !== null ? `+${formatDuration(seconds)}` : "—"}
                        {times && ` · ${formatTime(new Date(times[i]))}`}
                        {stop.dwellMinutes > 0 && (
                          <span className="text-ink-2"> · {t.stops.stays(formatDuration(stop.dwellMinutes * 60))}</span>
                        )}
                      </span>
                    </p>
                  </div>

                  <button
                    type="button"
                    aria-expanded={isEditing}
                    aria-label={
                      stop.dwellMinutes > 0
                        ? t.stops.dwellSet(stop.label, formatDuration(stop.dwellMinutes * 60))
                        : t.stops.dwellAsk(stop.label)
                    }
                    title={t.stops.dwellTitle}
                    onClick={() => setEditing(isEditing ? null : stop.id)}
                    className={`${iconButton} ${
                      isEditing ? "bg-sunken text-ink" : stop.dwellMinutes > 0 ? "text-accent hover:bg-hover" : "text-faint hover:bg-hover hover:text-ink"
                    }`}
                  >
                    <ClockIcon />
                  </button>
                  <button
                    type="button"
                    aria-expanded={isArriveEditing}
                    aria-label={t.stops.arriveAria(stop.label)}
                    title={t.stops.arriveTitle}
                    onClick={() => setArriveEditing(isArriveEditing ? null : stop.id)}
                    className={`${iconButton} ${
                      isArriveEditing ? "bg-sunken text-ink" : isArriveStop ? "text-accent hover:bg-hover" : "text-faint hover:bg-hover hover:text-ink"
                    }`}
                  >
                    <FlagIcon filled={isArriveStop} />
                  </button>
                  <button
                    type="button"
                    title={tripActive ? t.stops.lockedInTrip : locked ? t.stops.lockedTitle : t.stops.lockTitle}
                    disabled={tripActive}
                    aria-label={locked ? t.stops.unlock(stop.label) : t.stops.lock(stop.label, i + 1)}
                    aria-pressed={locked}
                    onClick={() => onToggleLock(stop.id)}
                    className={`${iconButton} ${
                      locked ? "bg-amber-500/15 text-amber-700 hover:bg-amber-500/25 dark:text-amber-300" : "text-faint hover:bg-hover hover:text-ink"
                    } ${tripActive ? "cursor-default hover:!bg-amber-500/15" : ""}`}
                  >
                    <LockIcon locked={locked} />
                  </button>
                  <button
                    type="button"
                    aria-label={t.stops.remove(stop.label)}
                    onClick={() => onRemove(stop.id)}
                    className={`${iconButton} text-muted hover:bg-hover hover:text-red-700 dark:hover:text-red-400`}
                  >
                    <CloseIcon />
                  </button>
                </div>

                {isArriveEditing && (
                  <div className="mb-1 ml-[3.25rem] mr-1 mt-1.5 flex items-center gap-2">
                    <label className="flex min-w-0 flex-1 items-center gap-2 text-xs font-medium text-ink-2">
                      <span className="truncate">{t.stops.arriveLabel(stop.label)}</span>
                      <input
                        type="time"
                        autoFocus
                        defaultValue={isArriveStop ? arriveTime : ""}
                        onChange={(e) => e.target.value && onArriveAt(stop.id, e.target.value)}
                        className="tabular h-9 w-[6.5rem] shrink-0 rounded-[var(--radius)] border border-line-strong bg-surface px-2 text-sm outline-none focus:border-accent"
                      />
                    </label>
                    {isArriveStop && (
                      <button
                        type="button"
                        onClick={() => {
                          onArriveAt(stop.id, null);
                          setArriveEditing(null);
                        }}
                        className="h-9 shrink-0 rounded-[var(--radius)] border border-line px-2 text-xs font-medium text-ink-2 hover:bg-hover"
                      >
                        {t.stops.arriveClear}
                      </button>
                    )}
                  </div>
                )}

                {isEditing && (
                  <div className="mb-1 ml-[3.25rem] mr-1 mt-1.5">
                    <DwellPicker
                      t={t}
                      label={t.stops.dwellGroup(stop.label)}
                      value={stop.dwellMinutes}
                      autoFocus
                      onChange={(minutes) => onDwell(stop.id, minutes)}
                    />
                  </div>
                )}
              </li>
            );
          })}
        </ol>
      )}

      {stops.length >= APPROX_FROM && (
        <p className="mb-3 rounded-[var(--radius)] bg-amber-500/15 px-3 py-2 text-xs text-amber-700 dark:text-amber-300">
          {t.stops.approximate}
        </p>
      )}

      <label htmlFor="campo-parada" className="mb-1 block text-xs text-muted">
        {t.stops.add}
      </label>
      <PlaceField
        id="campo-parada"
        value=""
        clearOnSubmit
        placeholder={t.startEnd.placeholder}
        busy={busyAdd}
        busyText={t.field.searching}
        suggestionsEnabled={suggestionsEnabled}
        suggestionsLabel={t.field.suggestions}
        confirmLabel={t.mobile.addStopConfirm}
        near={near}
        onSubmit={onAdd}
        onPick={onPick}
      />

      <button
        type="button"
        disabled={!canAddBreak}
        title={canAddBreak ? undefined : t.breaks.noLegs}
        onClick={onAddBreak}
        className="mt-3 flex h-10 w-full items-center gap-2 rounded-[var(--radius)] border border-dashed border-line-strong px-3 text-compact text-ink-2 enabled:hover:bg-hover disabled:opacity-50"
      >
        <CupIcon />
        <span>+ {t.breaks.addButton}</span>
      </button>
    </Block>
  );
}
