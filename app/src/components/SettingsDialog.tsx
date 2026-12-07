import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import type { Messages } from "../i18n";
import { LOCALE_NAMES, LOCALES, type LanguageChoice } from "../i18n/locale";
import {
  androidLinkHandlingEnabled,
  libraryInfo,
  libraryOpenDir,
  libraryResetDir,
  librarySetDir,
  notificationsAvailable,
  openAndroidLinkSettings,
  pickDataFolder,
  requestNotificationPermission,
  type LibraryInfo,
} from "../lib/engine";
import { formatBytes } from "../lib/library";
import { FolderIcon } from "./icons";
import { formatDuration } from "../lib/format";
import { ARRIVAL_WINDOW_OPTIONS, BRIGHTNESS_MIN, DEFAULT_SETTINGS, type FontSize, type SavedPlace, type Settings, type ThemeChoice } from "../lib/settings";
import { resolvePlace, reversePlace } from "../lib/engine";
import { PlaceField } from "./PlaceField";
import { CloseIcon } from "./icons";
import { currentPlatform } from "../lib/platform";
import { useCompact } from "../lib/use-compact";

interface Props {
  t: Messages;
  settings: Settings;
  onChange: (next: Settings) => void;
  onClose: () => void;
  /** Fecha as configurações e mostra o tutorial de novo. */
  onRestartTutorial: () => void;
  /** Versão instalada, para mostrar em Atualizações. */
  version: string;
  /** Procura uma versão nova agora (a tela mostra o aviso quando há). */
  onCheckUpdate: () => Promise<"found" | "none" | "error">;
}

const DWELL_OPTIONS = [0, 5, 10, 15, 20, 30, 45, 60, 90, 120];
const fieldClass =
  "h-10 w-full rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm outline-none hover:border-line-strong focus:border-accent";

/** Grupo de opções exclusivas, no estilo "controle segmentado" (igual ao do site). */
function Segmented<T extends string>({
  label,
  options,
  value,
  onSelect,
}: {
  label: string;
  options: { value: T; label: string }[];
  value: T;
  onSelect: (value: T) => void;
}) {
  return (
    <div
      role="group"
      aria-label={label}
      className="grid gap-0.5 rounded-[var(--radius)] bg-sunken p-0.5"
      style={{ gridTemplateColumns: `repeat(${options.length}, minmax(0, 1fr))` }}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={value === option.value}
          onClick={() => onSelect(option.value)}
          className={`h-8 rounded-[6px] px-1.5 text-xs font-medium ${
            value === option.value ? "bg-surface text-ink shadow-sm" : "text-muted hover:text-ink"
          }`}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

/** Uma linha: nome e explicação curta, com o controle embaixo. */
function Row({ title, hint, htmlFor, children }: { title: string; hint?: string; htmlFor?: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2 py-3">
      <div>
        {htmlFor ? (
          <label htmlFor={htmlFor} className="text-sm font-medium">
            {title}
          </label>
        ) : (
          <p className="text-sm font-medium">{title}</p>
        )}
        {hint && <p className="mt-0.5 text-xs text-muted">{hint}</p>}
      </div>
      {children}
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="px-5 pt-4">
      <h3 className="text-2xs font-semibold uppercase tracking-[0.06em] text-muted">{title}</h3>
      <div className="divide-y divide-line">{children}</div>
    </section>
  );
}

/** Interruptor com nome e explicação (a mesma forma dos outros interruptores do app). */
function SwitchRow({
  title,
  hint,
  checked,
  disabled = false,
  onToggle,
}: {
  title: string;
  hint: string;
  checked: boolean;
  disabled?: boolean;
  onToggle: () => void;
}) {
  return (
    <div className={`flex items-start justify-between gap-3 py-3 ${disabled ? "opacity-50" : ""}`}>
      <div className="min-w-0">
        <p className="text-sm font-medium">{title}</p>
        <p className="mt-0.5 text-xs text-muted">{hint}</p>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={title}
        disabled={disabled}
        onClick={onToggle}
        className={`relative mt-0.5 h-6 w-10 shrink-0 rounded-full transition-colors ${checked ? "bg-accent" : "bg-line-strong"}`}
      >
        <span
          aria-hidden="true"
          className={`absolute left-0.5 top-0.5 size-5 rounded-full bg-white shadow-sm transition-transform ${checked ? "translate-x-4" : ""}`}
        />
      </button>
    </div>
  );
}

/** Onde as rotas salvas ficam (banco e saved_maps): mostra a pasta e deixa trocar. Só nos computadores. */
function DataSection({ t }: { t: Messages }) {
  const L = t.library;
  const [info, setInfo] = useState<LibraryInfo | null>(null);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    libraryInfo()
      .then(setInfo)
      .catch(() => setInfo(null));
  }, []);

  const run = async (action: () => Promise<LibraryInfo>, ok: string) => {
    setBusy(true);
    try {
      setInfo(await action());
      setMessage({ text: ok, error: false });
    } catch (e) {
      const detail = (e as { message?: string })?.message;
      setMessage({ text: detail ? `${L.dataError} ${detail}` : L.dataError, error: true });
    } finally {
      setBusy(false);
    }
  };

  const browse = async () => {
    const folder = await pickDataFolder().catch(() => null);
    if (folder) await run(() => librarySetDir(folder), L.dataMoved);
  };

  const button = "min-h-9 rounded-[var(--radius)] border border-line-strong px-3 text-xs font-medium hover:bg-hover disabled:opacity-60";
  return (
    <Section title={L.dataTitle}>
      <Row title={L.dataPath} hint={L.dataHint}>
        <div className="flex items-center gap-2 rounded-[var(--radius)] border border-line bg-surface-2 px-3 py-2">
          <span className="text-muted">
            <FolderIcon />
          </span>
          <p className="min-w-0 flex-1 break-all text-xs" title={info?.dir ?? ""}>
            {info?.dir ?? info?.error ?? "…"}
          </p>
        </div>
        {info?.stats && <p className="text-xs text-muted">{L.dataStats(info.stats.active, formatBytes(info.stats.mapsBytes))}</p>}
        <div className="flex flex-wrap gap-2">
          <button type="button" disabled={busy} onClick={() => void browse()} className={button}>
            {L.browse}
          </button>
          <button type="button" disabled={busy || !info?.dir} onClick={() => void libraryOpenDir().catch(() => null)} className={button}>
            {L.openFolder}
          </button>
          {info?.dir && info.dir !== info.defaultDir && (
            <button type="button" disabled={busy} onClick={() => void run(libraryResetDir, L.dataMoved)} className={button}>
              {L.resetFolder}
            </button>
          )}
        </div>
        {message && (
          <p role="status" className={`text-xs ${message.error ? "text-red-700 dark:text-red-400" : "text-emerald-700 dark:text-emerald-400"}`}>
            {message.text}
          </p>
        )}
      </Row>
    </Section>
  );
}

/** Atualizações pelo GitHub: procurar sozinho ao abrir e o botão "Verificar agora". */
function UpdatesSection({
  t,
  settings,
  onChange,
  version,
  onCheck,
}: {
  t: Messages;
  settings: Settings;
  onChange: (next: Settings) => void;
  version: string;
  onCheck: () => Promise<"found" | "none" | "error">;
}) {
  const [state, setState] = useState<"idle" | "checking" | "none" | "found" | "error">("idle");
  const check = async () => {
    setState("checking");
    setState(await onCheck());
  };
  return (
    <Section title={t.settings.updates}>
      <SwitchRow
        title={t.settings.updatesAuto}
        hint={t.settings.updatesAutoHint}
        checked={settings.updates.auto}
        onToggle={() => onChange({ ...settings, updates: { ...settings.updates, auto: !settings.updates.auto } })}
      />
      <div className="flex flex-col gap-2 py-3">
        {version !== "" && <p className="text-xs text-muted">{t.settings.updatesVersion(version)}</p>}
        <div className="flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={state === "checking"}
            onClick={() => void check()}
            className="min-h-9 rounded-[var(--radius)] border border-line-strong px-3 text-xs font-medium hover:bg-hover disabled:opacity-60"
          >
            {t.settings.updatesCheck}
          </button>
          <p role="status" className="text-xs text-muted">
            {state === "checking" ? t.update.checking : state === "none" ? t.update.upToDate : state === "error" ? t.update.checkError : ""}
          </p>
        </div>
      </div>
    </Section>
  );
}

/** Notificações da viagem (Android): liga tudo, o card fixo e os avisos. Começam desligadas. */
function NotificationsSection({ t, settings, onChange }: { t: Messages; settings: Settings; onChange: (next: Settings) => void }) {
  const [denied, setDenied] = useState(false);
  const n = settings.notifications;
  const set = (patch: Partial<Settings["notifications"]>) => onChange({ ...settings, notifications: { ...n, asked: true, ...patch } });
  const toggleAll = async () => {
    if (n.enabled) {
      set({ enabled: false });
      return;
    }
    const granted = await requestNotificationPermission();
    setDenied(!granted);
    set({ enabled: granted });
  };
  return (
    <Section title={t.settings.notifications}>
      <SwitchRow title={t.settings.notifyOn} hint={t.settings.notifyOnHint} checked={n.enabled} onToggle={() => void toggleAll()} />
      {denied && <p className="pb-3 text-xs text-red-700 dark:text-red-400">{t.settings.notifyDenied}</p>}
      <SwitchRow
        title={t.settings.notifyCard}
        hint={t.settings.notifyCardHint}
        checked={n.card}
        disabled={!n.enabled}
        onToggle={() => set({ card: !n.card })}
      />
      <SwitchRow
        title={t.settings.notifyAlerts}
        hint={t.settings.notifyAlertsHint}
        checked={n.alerts}
        disabled={!n.enabled}
        onToggle={() => set({ alerts: !n.alerts })}
      />
    </Section>
  );
}

/** Configurações: idioma, tema, tamanho do texto e permanência padrão. Montada só quando abre. */
/** Local favorito: busca por endereço, coordenadas ou link; dá para remover. */
function DefaultPlaceRow({
  t,
  id,
  title,
  value,
  onChange,
}: {
  t: Messages;
  id: string;
  title: string;
  value: SavedPlace | null;
  onChange: (p: SavedPlace | null) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [missing, setMissing] = useState(false);
  const submit = async (text: string) => {
    if (!text.trim()) return;
    setBusy(true);
    setMissing(false);
    try {
      const found = await resolvePlace(text);
      if (!found) {
        setMissing(true);
        return;
      }
      const named = found.source === "coords" ? await reversePlace(found.lat, found.lng).catch(() => null) : null;
      onChange({ lat: found.lat, lng: found.lng, label: named?.label ?? found.label ?? text.trim() });
    } catch {
      setMissing(true);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Row title={title} hint={t.settings.defaultPlaceHint} htmlFor={id}>
      <PlaceField
        id={id}
        value={value?.label ?? ""}
        placeholder={t.startEnd.placeholder}
        onSubmit={(text) => void submit(text)}
        onPick={(s) => onChange({ lat: s.lat, lng: s.lng, label: s.label })}
        busy={busy}
        busyText={t.field.searching}
        suggestionsLabel={t.field.suggestions}
        suggestionsEnabled
        confirmLabel={t.mobile.confirmPlace}
      />
      {missing && <p className="mt-1 text-xs text-amber-700 dark:text-amber-300">{t.stops.notFound}</p>}
      {value && (
        <button
          type="button"
          onClick={() => onChange(null)}
          className="mt-1 self-start rounded-[var(--radius)] px-1 text-xs font-medium text-muted hover:text-ink"
        >
          {t.settings.removeDefault}
        </button>
      )}
    </Row>
  );
}

export function SettingsDialog({ t, settings, onChange, onClose, onRestartTutorial, version, onCheckUpdate }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const compactSettings = useCompact();
  const isAndroid = currentPlatform() === "android";
  const languageId = useId();
  const dwellId = useId();
  const [linksEnabled, setLinksEnabled] = useState(true);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  useEffect(() => {
    if (!isAndroid) return;
    const refresh = () => {
      void androidLinkHandlingEnabled().then(setLinksEnabled);
    };
    refresh();
    const onVis = () => {
      if (document.visibilityState === "visible") refresh();
    };
    document.addEventListener("visibilitychange", onVis);
    window.addEventListener("focus", refresh);
    return () => {
      document.removeEventListener("visibilitychange", onVis);
      window.removeEventListener("focus", refresh);
    };
  }, [isAndroid]);

  const set = <K extends keyof Settings>(key: K, value: Settings[K]) => onChange({ ...settings, [key]: value });

  const themes = (["system", "light", "dark"] as const).map((value) => ({ value, label: t.settings.themes[value] }));
  const fonts = (["sm", "md", "lg", "xl"] as const).map((value) => ({ value, label: t.settings.fonts[value] }));
  const dwellOptions = DWELL_OPTIONS.includes(settings.defaultDwellMinutes)
    ? DWELL_OPTIONS
    : [...DWELL_OPTIONS, settings.defaultDwellMinutes].sort((a, b) => a - b);

  return (
    <dialog
      ref={ref}
      aria-labelledby="config-titulo"
      onClose={onClose}
      onClick={(e) => {
        if (e.target === e.currentTarget) ref.current?.close();
      }}
      className="m-auto max-h-[min(44rem,calc(100dvh-2rem))] w-[min(32rem,calc(100vw-2rem))] overflow-hidden rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50 open:flex open:flex-col"
    >
      <header className="flex shrink-0 items-center justify-between gap-3 border-b border-line px-5 py-3.5">
        <h2 id="config-titulo" className="text-base font-semibold">
          {t.settings.title}
        </h2>
        <button
          type="button"
          onClick={() => ref.current?.close()}
          aria-label={t.settings.close}
          className="grid size-8 place-items-center rounded-[var(--radius)] text-muted hover:bg-hover hover:text-ink"
        >
          <CloseIcon />
        </button>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain pb-4">
        <Section title={t.settings.appearance}>
          <Row title={t.settings.language} hint={t.settings.languageHint} htmlFor={languageId}>
            <select
              id={languageId}
              value={settings.language}
              onChange={(e) => set("language", e.target.value as LanguageChoice)}
              className={fieldClass}
            >
              <option value="system">{t.settings.system}</option>
              {LOCALES.map((locale) => (
                <option key={locale} value={locale} lang={locale}>
                  {LOCALE_NAMES[locale]}
                </option>
              ))}
            </select>
          </Row>
          <Row title={t.settings.theme}>
            <Segmented
              label={t.settings.theme}
              options={themes}
              value={settings.theme}
              onSelect={(v: ThemeChoice) => set("theme", v)}
            />
          </Row>
          <Row title={t.settings.fontSize} hint={t.settings.fontHint}>
            <Segmented
              label={t.settings.fontSize}
              options={fonts}
              value={settings.fontSize}
              onSelect={(v: FontSize) => set("fontSize", v)}
            />
          </Row>
        </Section>

        <Section title={t.settings.route}>
          <Row title={t.settings.defaultDwell} hint={t.settings.defaultDwellHint} htmlFor={dwellId}>
            <select
              id={dwellId}
              aria-label={t.settings.defaultDwellGroup}
              value={settings.defaultDwellMinutes}
              onChange={(e) => set("defaultDwellMinutes", Number(e.target.value))}
              className={`${fieldClass} tabular`}
            >
              {dwellOptions.map((m) => (
                <option key={m} value={m}>
                  {m === 0 ? t.dwell.none : formatDuration(m * 60)}
                </option>
              ))}
            </select>
          </Row>
          <Row title={t.settings.arrivalWindow} hint={t.settings.arrivalWindowHint}>
            <select
              aria-label={t.settings.arrivalWindow}
              value={settings.arrivalWindowMinutes}
              onChange={(e) => set("arrivalWindowMinutes", Number(e.target.value))}
              className={`${fieldClass} tabular`}
            >
              {ARRIVAL_WINDOW_OPTIONS.map((m) => (
                <option key={m} value={m}>
                  {m === 0 ? t.settings.arrivalWindowOff : `±${m} min`}
                </option>
              ))}
            </select>
          </Row>
          {(["defaultStart", "defaultEnd"] as const).map((key) => (
            <DefaultPlaceRow
              key={key}
              t={t}
              id={`padrao-${key}`}
              title={t.settings[key]}
              value={settings[key]}
              onChange={(p) => set(key, p)}
            />
          ))}
          {isAndroid && (
            <Row title={t.settings.appLinksTitle} hint={t.settings.appLinksHint}>
              <div className="flex flex-wrap items-center gap-2.5">
                <button
                  type="button"
                  onClick={() => void openAndroidLinkSettings()}
                  className="self-start rounded-[var(--radius)] border border-line-strong px-3 py-1.5 text-xs font-medium hover:bg-hover"
                >
                  {t.settings.appLinksButton}
                </button>
                {linksEnabled && (
                  <span className="text-xs font-medium text-emerald-700 dark:text-emerald-400">
                    {t.settings.appLinksEnabled}
                  </span>
                )}
              </div>
            </Row>
          )}
        </Section>

        <Section title={t.settings.tripTitle}>
          <SwitchRow
            title={t.settings.keepAwake}
            hint={t.settings.keepAwakeHint}
            checked={settings.tripScreen.keepAwake}
            onToggle={() => set("tripScreen", { ...settings.tripScreen, keepAwake: !settings.tripScreen.keepAwake })}
          />
          {isAndroid && (
            <SwitchRow
              title={t.settings.highBrightness}
              hint={t.settings.highBrightnessHint}
              checked={settings.tripScreen.highBrightness}
              onToggle={() =>
                set("tripScreen", { ...settings.tripScreen, highBrightness: !settings.tripScreen.highBrightness })
              }
            />
          )}
          {isAndroid && settings.tripScreen.highBrightness && (
            <Row title={t.settings.brightnessLevel}>
              <div className="flex items-center gap-3">
                <input
                  type="range"
                  min={BRIGHTNESS_MIN}
                  max={100}
                  step={5}
                  value={settings.tripScreen.brightness}
                  aria-label={t.settings.brightnessLevel}
                  onChange={(e) => set("tripScreen", { ...settings.tripScreen, brightness: Number(e.target.value) })}
                  className="h-8 w-full accent-[var(--color-accent)]"
                />
                <span className="tabular w-12 shrink-0 text-right text-compact font-medium">{settings.tripScreen.brightness}%</span>
              </div>
            </Row>
          )}
        </Section>

        {notificationsAvailable() && <NotificationsSection t={t} settings={settings} onChange={onChange} />}

        {!compactSettings && <DataSection t={t} />}

        <UpdatesSection t={t} settings={settings} onChange={onChange} version={version} onCheck={onCheckUpdate} />

        {!isAndroid && !compactSettings && (
          <Section title={t.settings.blocks}>
            <Row title={t.settings.blocksPosition} hint={t.settings.blocksHint}>
              <button
                type="button"
                onClick={() => set("layout", DEFAULT_SETTINGS.layout)}
                className="self-start rounded-[var(--radius)] border border-line-strong px-3 py-1.5 text-xs font-medium hover:bg-hover"
              >
                {t.settings.resetBlocks}
              </button>
            </Row>
          </Section>
        )}

        <Section title={t.tour.help}>
          <Row title={t.tour.restart} hint={t.tour.restartHint}>
            <button
              type="button"
              onClick={onRestartTutorial}
              className="self-start rounded-[var(--radius)] border border-line-strong px-3 py-1.5 text-xs font-medium hover:bg-hover"
            >
              {t.tour.restart}
            </button>
          </Row>
        </Section>
      </div>

      <footer className="flex shrink-0 items-center justify-between gap-2 border-t border-line px-5 py-3">
        <button
          type="button"
          onClick={() => onChange({ ...DEFAULT_SETTINGS })}
          className="rounded-[var(--radius)] px-2 py-1.5 text-xs font-medium text-muted hover:bg-hover hover:text-ink"
        >
          {t.settings.resetAll}
        </button>
        <button
          type="button"
          onClick={() => ref.current?.close()}
          className="h-9 rounded-[var(--radius)] bg-accent px-4 text-sm font-medium text-on-ink hover:opacity-90"
        >
          {t.settings.done}
        </button>
      </footer>
    </dialog>
  );
}
