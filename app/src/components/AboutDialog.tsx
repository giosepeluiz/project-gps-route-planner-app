import { openUrl } from "@tauri-apps/plugin-opener";
import { getVersion as mapLibreVersion } from "maplibre-gl";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Messages } from "../i18n";
import { LOCALE_NAMES, type Locale } from "../i18n/locale";
import { serviceStatus, type ServiceStatus } from "../lib/engine";
import { FONT_PX, type Settings } from "../lib/settings";
import { CloseIcon } from "./icons";

interface Props {
  t: Messages;
  locale: Locale;
  settings: Settings;
  /** Tema em uso (o "Sistema" já resolvido). */
  theme: "light" | "dark";
  onNotify: (text: string) => void;
  onClose: () => void;
}

const AUTHOR = "Giosepe Luiz dos Santos";
const collaboration = (and: string) => `Anthropic Claude Fable 5.2 ${and} Opus 5.5`;
const MAX_STOPS = 20;

const CONTACTS = [
  { name: "Instagram", handle: "@giosepeluiz", href: "https://instagram.com/giosepeluiz" },
  { name: "GitHub", handle: "giosepeluiz", href: "https://github.com/giosepeluiz" },
  { name: "Facebook", handle: "giosepeluiz", href: "https://facebook.com/giosepeluiz" },
  { name: "email", handle: "contato@arqueirover.de", href: "mailto:contato@arqueirover.de" },
];

type State = keyof Messages["about"]["states"];

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="px-5 pt-5">
      <h3 className="mb-2 text-2xs font-semibold uppercase tracking-[0.06em] text-muted">{title}</h3>
      {children}
    </section>
  );
}

function StateTag({ t, state }: { t: Messages; state: State }) {
  const tone =
    state === "on" || state === "always"
      ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
      : state === "dev"
        ? "bg-amber-500/15 text-amber-800 dark:text-amber-300"
        : "bg-sunken text-muted";
  return <span className={`shrink-0 rounded-md px-1.5 py-0.5 text-2xs font-semibold ${tone}`}>{t.about.states[state]}</span>;
}

/** Link que abre no navegador do sistema (o webview não abre sozinho). */
function External({ href, className, children }: { href: string; className?: string; children: ReactNode }) {
  return (
    <a
      href={href}
      onClick={(e) => {
        e.preventDefault();
        void openUrl(href);
      }}
      className={className}
    >
      {children}
    </a>
  );
}

/** Uma linha da lista de serviços: o quê, para quê e se está ligado. */
function Service({ t, name, role, state, href }: { t: Messages; name: string; role: string; state: State; href?: string }) {
  return (
    <li className="flex items-start justify-between gap-3 py-2">
      <div className="min-w-0">
        <p className="text-sm font-medium">
          {href ? (
            <External href={href} className="hover:underline">
              {name}
            </External>
          ) : (
            name
          )}
        </p>
        <p className="text-xs text-muted">{role}</p>
      </div>
      <StateTag t={t} state={state} />
    </li>
  );
}

/** Tela Sobre: autoria, contatos, serviços, IA, privacidade e informações técnicas. Montada só quando abre. */
export function AboutDialog({ t, locale, settings, theme, onNotify, onClose }: Props) {
  const a = t.about;
  const ref = useRef<HTMLDialogElement>(null);
  const [status, setStatus] = useState<ServiceStatus | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  // O que está ligado (só booleanos), buscado ao abrir.
  useEffect(() => {
    serviceStatus()
      .then(setStatus)
      .catch(() => setStatus(null));
  }, []);

  const version = status?.engineVersion ?? "…";
  const s = (flag: boolean | undefined): State => (status === null ? "unknown" : flag ? "on" : "off");

  const technical: [string, string][] = [
    [a.tech.app, `${t.app.title} ${version} (${a.betaLabel})`],
    [a.tech.framework, "Tauri 2 · Rust"],
    [a.tech.map, `MapLibre GL JS ${mapLibreVersion()} · OpenFreeMap Liberty`],
    [a.tech.ui, "React 19 · Tailwind CSS 4 · TypeScript"],
    [a.tech.order, a.tech.orderValue],
    [a.tech.limit, a.tech.limitValue(MAX_STOPS)],
    [a.tech.language, LOCALE_NAMES[locale]],
    [a.tech.theme, a.tech.themeValue(theme === "dark")],
    [a.tech.fontSize, `${t.settings.fonts[settings.fontSize]} (${FONT_PX[settings.fontSize]} px)`],
    [a.tech.browserLanguage, navigator.language],
    [a.tech.screen, a.tech.screenValue(window.innerWidth, window.innerHeight, window.devicePixelRatio)],
    [a.tech.browser, navigator.userAgent],
  ];

  const copyTechnical = () => {
    const text = [
      ...technical.map(([key, value]) => `${key}: ${value}`),
      `${a.developedBy} ${AUTHOR}${a.withHelp} ${collaboration(a.and)}.`,
    ].join("\n");
    void navigator.clipboard?.writeText(text).then(
      () => onNotify(a.technicalCopied),
      () => onNotify(t.common.copyFailed),
    );
  };

  return (
    <dialog
      ref={ref}
      aria-labelledby="sobre-titulo"
      onClose={onClose}
      onClick={(e) => {
        if (e.target === e.currentTarget) ref.current?.close();
      }}
      className="m-auto max-h-[min(48rem,calc(100dvh-2rem))] w-[min(40rem,calc(100vw-2rem))] overflow-hidden rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50 open:flex open:flex-col"
    >
      <header className="flex shrink-0 items-center justify-between gap-3 border-b border-line px-5 py-3.5">
        <h2 id="sobre-titulo" className="text-base font-semibold">
          {a.title}
        </h2>
        <button
          type="button"
          onClick={() => ref.current?.close()}
          aria-label={t.common.close}
          className="grid size-8 place-items-center rounded-[var(--radius)] text-muted hover:bg-hover hover:text-ink"
        >
          <CloseIcon />
        </button>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain pb-5 select-text">
        <div className="flex items-center gap-3.5 px-5 pt-5">
          <img src="/app-icon.svg" alt="" className="size-11 shrink-0 rounded-xl" />
          <div>
            <p className="flex items-center gap-2 text-lg font-semibold leading-tight">
              {t.app.title}
              <span className="rounded-md bg-amber-500/15 px-1.5 py-0.5 text-2xs font-semibold uppercase tracking-wide text-amber-800 dark:text-amber-300">
                {a.beta}
              </span>
            </p>
            <p className="text-xs text-muted">{a.version(`${version} (${a.betaLabel})`)}</p>
          </div>
        </div>
        <p className="mx-5 mt-3 rounded-[var(--radius)] border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs leading-relaxed">
          {a.betaNote}
        </p>
        <p className="px-5 pt-3 text-sm leading-relaxed text-ink-2">{a.intro}</p>

        <Section title={a.authorship}>
          <p className="text-sm leading-relaxed">
            {a.developedBy} <strong className="font-semibold">{AUTHOR}</strong>
            {a.withHelp} <strong className="font-semibold">{collaboration(a.and)}</strong>.
          </p>
          <ul className="mt-3 grid grid-cols-2 gap-2">
            {CONTACTS.map((contact) => (
              <li key={contact.name}>
                <External
                  href={contact.href}
                  className="flex flex-col rounded-[var(--radius)] border border-line px-3 py-2 hover:border-line-strong hover:bg-hover"
                >
                  <span className="text-2xs font-medium text-muted">{contact.name === "email" ? a.email : contact.name}</span>
                  <span className="truncate text-sm font-medium">{contact.handle}</span>
                </External>
              </li>
            ))}
          </ul>
        </Section>

        <Section title={a.services}>
          <ul className="divide-y divide-line">
            <Service t={t} name="OpenFreeMap · OpenStreetMap" role={a.serviceRoles.map} state="always" href="https://openfreemap.org" />
            <Service t={t} name="Nominatim (OpenStreetMap)" role={a.serviceRoles.nominatim} state="always" href="https://nominatim.org" />
            <Service t={t} name="TomTom" role={a.serviceRoles.tomtom} state={s(status?.tomtom)} href="https://developer.tomtom.com" />
            <Service
              t={t}
              name="OpenRouteService"
              role={a.serviceRoles.ors}
              state={s(status?.openrouteservice)}
              href="https://openrouteservice.org"
            />
            <Service t={t} name={a.serviceRoles.estimateName} role={a.serviceRoles.estimate} state="always" />
          </ul>
        </Section>

        <Section title={a.intelligences}>
          <ul className="divide-y divide-line">
            <Service
              t={t}
              name="Google Gemini"
              role={a.serviceRoles.gemini}
              state={s(status?.gemini)}
              href="https://aistudio.google.com"
            />
            <Service t={t} name="Groq" role={a.serviceRoles.groq} state={s(status?.groq)} href="https://console.groq.com" />
          </ul>
          <p className="mt-2 text-xs leading-relaxed text-muted">{a.aiNote}</p>
        </Section>

        <Section title={a.privacy}>
          <p className="text-xs leading-relaxed text-muted">{a.privacyApp}</p>
        </Section>

        <Section title={a.technical}>
          <dl className="overflow-hidden rounded-[var(--radius)] border border-line">
            {technical.map(([key, value], i) => (
              <div key={key} className={`grid grid-cols-[9rem_1fr] gap-3 px-3 py-1.5 ${i > 0 ? "border-t border-line" : ""}`}>
                <dt className="text-xs text-muted">{key}</dt>
                <dd className="break-words text-xs">{value}</dd>
              </div>
            ))}
          </dl>
          <button
            type="button"
            onClick={copyTechnical}
            className="mt-2.5 rounded-[var(--radius)] border border-line-strong px-3 py-1.5 text-xs font-medium hover:bg-hover"
          >
            {a.copyTechnical}
          </button>
        </Section>
      </div>

      <footer className="flex shrink-0 justify-end border-t border-line px-5 py-3">
        <button
          type="button"
          onClick={() => ref.current?.close()}
          className="h-9 rounded-[var(--radius)] bg-accent px-4 text-sm font-medium text-on-ink hover:opacity-90"
        >
          {t.common.close}
        </button>
      </footer>
    </dialog>
  );
}
