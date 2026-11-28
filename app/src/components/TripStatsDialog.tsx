import { useEffect, useId, useRef, useState } from "react";
import type { Messages } from "../i18n";
import { sendTripReport, tripReportAvailable, type RouteChange, type TripSummary } from "../lib/engine";
import { formatDuration, formatKm, formatTime } from "../lib/format";
import { CheckIcon } from "./icons";

const SENT_KEY = "rotas:relatorio:enviado";
/** Depois de um envio, novo envio só depois deste tempo (no aparelho e no servidor). */
const COOLDOWN_MS = 30 * 60_000;
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

function lastSentAt(): number {
  try {
    return Number(localStorage.getItem(SENT_KEY)) || 0;
  } catch {
    return 0;
  }
}

type SendState = "ask" | "sending" | "sent" | "failed" | "unavailable";

interface Props {
  t: Messages;
  summary: TripSummary;
  onClose: () => void;
  /** Relatório final em PDF. */
  onReport: () => void;
  reporting: boolean;
  /** Monta o relatório anônimo (null = viagem pequena demais ou sem dados). Só é chamado ao abrir. */
  buildReport: () => Promise<Record<string, unknown> | null>;
  /** Aviso de confirmação quando o envio anônimo é concluído. */
  onSent?: (message: string) => void;
}

/** Linha da tabela previsto × real; `strong` destaca o previsto já somado das alterações. */
function Row({ label, planned, actual, strong = false, muted = false }: { label: string; planned: string | null; actual: string | null; strong?: boolean; muted?: boolean }) {
  return (
    <div
      className={`grid grid-cols-[1fr_5.5rem_5.5rem] gap-2 border-t border-line px-3 py-2 text-compact first:border-t-0 ${
        strong ? "bg-sunken/60 font-semibold" : ""
      }`}
    >
      <span className={muted ? "pl-3 text-muted" : strong ? "" : "text-muted"}>{label}</span>
      <span className={`tabular text-right ${strong ? "" : "text-muted"}`}>{planned ?? "—"}</span>
      <span className="tabular text-right font-medium">{actual ?? ""}</span>
    </div>
  );
}

const signed = (n: number, text: string) => `${n < 0 ? "−" : "+"}${text}`;

/** Nome de uma mudança de rota: parada incluída, retirada ou as duas coisas. */
function changeLabel(t: Messages, c: RouteChange): string {
  if (c.added > 0 && c.removed === 0) return t.trip.stats.added(c.added);
  if (c.removed > 0 && c.added === 0) return t.trip.stats.removed(c.removed);
  return t.trip.stats.changed;
}

/**
 * Estatísticas da viagem: previsto contra o real. Se a pessoa mudou a rota no meio do caminho,
 * cada mudança aparece logo abaixo do previsto, como um aditivo, e o total é o previsto com
 * as alterações, que é o que se compara com o real. Depois, o envio opcional das estatísticas
 * anônimas por e-mail (só com o consentimento), igual ao site.
 */
export function TripStatsDialog({ t, summary, onClose, onReport, reporting, buildReport, onSent }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const s = t.trip.stats;
  const r = t.trip.report;
  const copyId = useId();
  const emailId = useId();
  const [report, setReport] = useState<Record<string, unknown> | null>(null);
  const [available, setAvailable] = useState(false);
  const [state, setState] = useState<SendState>("ask");
  const [wantCopy, setWantCopy] = useState(false);
  const [email, setEmail] = useState("");
  const [emailError, setEmailError] = useState(false);
  const [preview, setPreview] = useState(false);
  const allowed = Date.now() - lastSentAt() >= COOLDOWN_MS;

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  // Ao abrir: o servidor tem o envio ligado? E o relatório (anônimo) desta viagem.
  useEffect(() => {
    let cancelled = false;
    void Promise.all([tripReportAvailable().catch(() => false), buildReport().catch(() => null)]).then(([on, built]) => {
      if (cancelled) return;
      setAvailable(on);
      setReport(built);
    });
    return () => {
      cancelled = true;
    };
    // O relatório é montado uma vez, quando o diálogo abre.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const send = async () => {
    if (!report) return;
    const copyTo = wantCopy ? email.trim() : null;
    if (copyTo !== null && !EMAIL_RE.test(copyTo)) {
      setEmailError(true);
      return;
    }
    setState("sending");
    try {
      const outcome = await sendTripReport(report, copyTo);
      const ok = outcome === "sent";
      setState(ok ? "sent" : outcome === "unavailable" ? "unavailable" : "failed");
      // Também conta como enviado quando o servidor recusa por excesso: espera os 30 min.
      if (ok || outcome === "tooMany") {
        try {
          localStorage.setItem(SENT_KEY, String(Date.now()));
        } catch {
          // o servidor continua limitando por IP
        }
      }
      if (ok) onSent?.(r.sent);
    } catch {
      setState("failed");
    }
  };

  const changes = summary.changes ?? [];
  const adjusted = changes.length > 0;
  const plannedSeconds = summary.adjustedPlannedSeconds ?? summary.plannedSeconds;
  const diff = plannedSeconds === null ? null : summary.actualSeconds - plannedSeconds;
  const verdict =
    diff === null
      ? null
      : Math.abs(diff) < 60
        ? s.onTime
        : diff < 0
          ? s.faster(formatDuration(-diff))
          : s.slower(formatDuration(diff));
  const dur = (seconds: number | null) => (seconds === null ? null : formatDuration(seconds));
  const km = (meters: number | null) => (meters === null ? null : formatKm(meters));

  return (
    <dialog
      ref={ref}
      aria-labelledby="estatisticas-titulo"
      onClose={onClose}
      className="m-auto max-h-[calc(100dvh-2rem)] w-[min(30rem,calc(100vw-2rem))] overflow-y-auto rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50"
    >
      <div className="flex flex-col gap-3 px-6 pb-5 pt-6">
        <div>
          <h2 id="estatisticas-titulo" className="text-base font-semibold">
            {s.title}
          </h2>
          <p className="mt-0.5 text-xs text-muted">{s.lead}</p>
        </div>
        {verdict && <p className="text-sm font-medium text-accent">{verdict}</p>}

        <div className="overflow-hidden rounded-[var(--radius)] border border-line">
          <div className="grid grid-cols-[1fr_5.5rem_5.5rem] gap-2 bg-sunken px-3 py-1.5 text-2xs font-semibold uppercase tracking-wide text-muted">
            <span />
            <span className="text-right">{s.planned}</span>
            <span className="text-right">{s.actual}</span>
          </div>

          {adjusted ? (
            <>
              <Row label={`${s.time} · ${s.original}`} planned={dur(summary.plannedSeconds)} actual={null} />
              {changes.map((c, i) => (
                <Row
                  key={`t${i}`}
                  muted
                  label={changeLabel(t, c)}
                  planned={signed(c.deltaSeconds, formatDuration(Math.abs(c.deltaSeconds)))}
                  actual={null}
                />
              ))}
              <Row strong label={`${s.time} · ${s.adjusted}`} planned={dur(plannedSeconds)} actual={formatDuration(summary.actualSeconds)} />
            </>
          ) : (
            <Row label={s.time} planned={dur(summary.plannedSeconds)} actual={formatDuration(summary.actualSeconds)} />
          )}

          <Row
            label={s.arrival}
            planned={
              (summary.adjustedPlannedArriveAt ?? summary.plannedArriveAt) === null
                ? null
                : formatTime(new Date((summary.adjustedPlannedArriveAt ?? summary.plannedArriveAt) as number))
            }
            actual={formatTime(new Date(summary.arrivedAt))}
          />

          {adjusted ? (
            <>
              <Row label={`${s.distance} · ${s.original}`} planned={km(summary.plannedMeters)} actual={null} />
              {changes.map((c, i) => (
                <Row
                  key={`d${i}`}
                  muted
                  label={changeLabel(t, c)}
                  planned={signed(c.deltaMeters, formatKm(Math.abs(c.deltaMeters)))}
                  actual={null}
                />
              ))}
              <Row
                strong
                label={`${s.distance} · ${s.adjusted}`}
                planned={km(summary.adjustedPlannedMeters ?? summary.plannedMeters)}
                actual={formatKm(summary.actualMeters)}
              />
            </>
          ) : (
            <Row label={s.distance} planned={km(summary.plannedMeters)} actual={formatKm(summary.actualMeters)} />
          )}

          <Row label={s.stopped} planned={null} actual={formatDuration(summary.stoppedSeconds)} />
          <Row label={s.speed} planned={null} actual={summary.averageKmh === null ? "—" : `${summary.averageKmh.toFixed(0)} km/h`} />
          <Row label={s.stops} planned={null} actual={String(summary.stopsDone)} />
        </div>
        {adjusted && <p className="text-xs text-muted">{s.changesNote}</p>}

        {available && report && (allowed || state === "sent") && (
          <section aria-labelledby="estatisticas-envio" className="flex flex-col gap-2.5 rounded-[var(--radius)] border border-line p-3.5">
            <h3 id="estatisticas-envio" className="text-sm font-semibold">
              {r.title}
            </h3>
            {state === "sent" ? (
              <div
                role="status"
                className="flex items-center gap-2.5 rounded-[var(--radius)] border border-emerald-500/30 bg-emerald-500/12 px-3 py-2.5 text-compact font-medium text-emerald-800 dark:text-emerald-300"
              >
                <span className="shrink-0">
                  <CheckIcon />
                </span>
                <span>{r.sent}</span>
              </div>
            ) : (
              <>
                <p className="text-xs leading-relaxed text-ink-2">{r.body}</p>
                <button
                  type="button"
                  aria-expanded={preview}
                  onClick={() => setPreview((v) => !v)}
                  className="self-start text-xs font-medium text-accent hover:underline"
                >
                  {r.preview}
                </button>
                {preview && (
                  <pre className="max-h-48 overflow-auto whitespace-pre-wrap break-words rounded-[var(--radius)] bg-sunken p-2.5 text-2xs leading-relaxed text-ink-2">
                    {JSON.stringify(report, null, 2)}
                  </pre>
                )}
                <div className="flex items-center justify-between gap-3">
                  <label htmlFor={copyId} className="text-compact text-ink-2">
                    {r.copy}
                  </label>
                  <button
                    id={copyId}
                    type="button"
                    role="switch"
                    aria-checked={wantCopy}
                    onClick={() => setWantCopy((v) => !v)}
                    className={`relative h-6 w-10 shrink-0 rounded-full transition-colors ${wantCopy ? "bg-accent" : "bg-line-strong"}`}
                  >
                    <span
                      aria-hidden="true"
                      className={`absolute left-0.5 top-0.5 size-5 rounded-full bg-white shadow-sm transition-transform ${wantCopy ? "translate-x-4" : ""}`}
                    />
                  </button>
                </div>
                {wantCopy && (
                  <div className="flex flex-col gap-1">
                    <label htmlFor={emailId} className="text-xs font-medium text-ink-2">
                      {r.email}
                    </label>
                    <input
                      id={emailId}
                      type="email"
                      inputMode="email"
                      autoComplete="email"
                      maxLength={254}
                      value={email}
                      aria-invalid={emailError || undefined}
                      onChange={(e) => {
                        setEmail(e.target.value);
                        setEmailError(false);
                      }}
                      className="h-10 w-full rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm text-ink outline-none focus:border-accent"
                    />
                    <p className={`text-2xs ${emailError ? "text-red-700 dark:text-red-400" : "text-muted"}`}>
                      {emailError ? r.invalidEmail : r.emailNote}
                    </p>
                  </div>
                )}
                {(state === "failed" || state === "unavailable") && (
                  <p role="alert" className="text-xs text-red-700 dark:text-red-400">
                    {state === "failed" ? r.failed : r.unavailable}
                  </p>
                )}
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => ref.current?.close()}
                    className="min-h-10 flex-1 rounded-[var(--radius)] border border-line-strong px-3 text-compact font-medium text-ink-2 hover:bg-hover"
                  >
                    {r.notNow}
                  </button>
                  <button
                    type="button"
                    onClick={() => void send()}
                    disabled={state === "sending"}
                    className="min-h-10 flex-1 rounded-[var(--radius)] bg-accent px-3 text-compact font-semibold text-on-ink hover:opacity-90 disabled:opacity-60"
                  >
                    {state === "sending" ? r.sending : r.send}
                  </button>
                </div>
              </>
            )}
          </section>
        )}

        <div className="flex justify-end gap-2">
          <button
            type="button"
            disabled={reporting}
            onClick={onReport}
            className="min-h-10 rounded-[var(--radius)] border border-line-strong px-4 text-sm font-medium hover:bg-hover disabled:opacity-60"
          >
            {reporting ? t.actions.reportPreparing : s.finalReport}
          </button>
          <button
            type="button"
            autoFocus
            onClick={() => ref.current?.close()}
            className="min-h-10 rounded-[var(--radius)] bg-accent px-5 text-sm font-medium text-on-ink hover:opacity-90"
          >
            {t.trip.close}
          </button>
        </div>
      </div>
    </dialog>
  );
}
