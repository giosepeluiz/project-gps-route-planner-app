import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Messages } from "../i18n";
import { googleMapsLinks, navigationLinks, type NavigationApp } from "../lib/engine";
import type { RouteState } from "../lib/route";
import { Block, type BlockFrame } from "./Block";
import { CopyIcon, ExternalIcon, LinkIcon, NavigateIcon, ReportIcon, ShareIcon } from "./icons";
import { useCompact } from "../lib/use-compact";

interface Props {
  frame?: BlockFrame;
  t: Messages;
  route: RouteState;
  onCopyLink: () => void;
  /** Copia a rota em texto, com horários. */
  onCopyText: () => void;
  /** Relatório de saída em PDF. */
  onReport: () => void;
  /** Abre a folha de compartilhar do sistema (ou copia o link, onde não há). */
  onShare: () => void;
  /** Gerando o PDF. */
  reporting: boolean;
}

/** Bloco "Abrir e compartilhar": Google Maps, navegar até a próxima e link da rota. */
export function ActionsBlock({ t, route, onCopyLink, onCopyText, onReport, onShare, reporting, frame }: Props) {
  const compact = useCompact();
  const { start, end, endSame, stops } = route;
  const finalPlace = endSame ? start : end;
  const ready = start !== null && (stops.length > 0 || (finalPlace !== null && !endSame));
  const [links, setLinks] = useState<string[]>([]);
  const [apps, setApps] = useState<NavigationApp[]>([]);

  const sequence = start ? [start, ...stops, ...(finalPlace ? [finalPlace] : [])] : [];
  const sequenceKey = sequence.map((p) => `${p.lat},${p.lng}`).join("|");
  const done = new Set(route.done);
  const next = stops.find((s) => !done.has(s.id)) ?? finalPlace;

  useEffect(() => {
    if (!ready) {
      setLinks([]);
      return;
    }
    googleMapsLinks(sequence.map(({ lat, lng }) => ({ lat, lng })))
      .then(setLinks)
      .catch(() => setLinks([]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sequenceKey, ready]);

  useEffect(() => {
    if (!next || !ready) {
      setApps([]);
      return;
    }
    navigationLinks(next.lat, next.lng).then(setApps).catch(() => setApps([]));
  }, [next?.lat, next?.lng, ready]);

  const open = (href: string) => void openUrl(href);
  const iconTool =
    "flex h-10 items-center justify-center rounded-[var(--radius)] border border-line text-ink-2 hover:border-line-strong hover:bg-hover hover:text-accent disabled:opacity-50";
  const button =
    "flex h-10 w-full items-center gap-2 rounded-[var(--radius)] border border-line px-3 text-left text-compact hover:bg-hover";

  return (
    <Block id="acoes" frame={frame} title={t.blocks.actions} summary={t.blocks.actionsSummary} defaultOpen={false}>
      {!ready ? (
        <p className="text-compact text-muted">{t.actions.needStops}</p>
      ) : (
        <div className="space-y-2">
          {!compact && (
            <div role="toolbar" aria-label={t.blocks.actions} className="grid grid-cols-[repeat(auto-fit,minmax(2.75rem,1fr))] gap-2">
              {links.map((link, i) => (
                <button key={link} type="button" className={iconTool} title={t.actions.openGoogle} aria-label={t.actions.openGoogle} onClick={() => open(link)}>
                  <ExternalIcon />
                  {links.length > 1 && <span className="tabular ml-1 text-2xs">{i + 1}</span>}
                </button>
              ))}
              <button type="button" className={iconTool} title={t.actions.copy} aria-label={t.actions.copy} onClick={onCopyText}>
                <CopyIcon />
              </button>
              <button type="button" className={iconTool} title={t.actions.share} aria-label={t.actions.share} onClick={onShare}>
                <ShareIcon />
              </button>
              <button
                type="button"
                className={iconTool}
                disabled={reporting}
                title={reporting ? t.actions.reportPreparing : t.actions.departureReport}
                aria-label={t.actions.departureReport}
                onClick={onReport}
              >
                <ReportIcon />
              </button>
              <button type="button" className={iconTool} title={t.actions.copyLink} aria-label={t.actions.copyLink} onClick={onCopyLink}>
                <LinkIcon />
              </button>
            </div>
          )}
          {compact && links.map((link, i) => (
            <button key={link} type="button" className={button} onClick={() => open(link)}>
              <ExternalIcon />
              <span>
                {t.actions.openGoogle}
                {links.length > 1 && ` (${t.actions.part(i + 1, links.length)})`}
              </span>
            </button>
          ))}
          {compact && links.length > 1 && <p className="text-xs text-muted">{t.actions.split(9, false)}</p>}

          {apps.length > 0 && (
            <div>
              <p className="mb-1 mt-3 flex items-center gap-1.5 text-xs text-muted">
                <NavigateIcon />
                {next === finalPlace && stops.every((s) => done.has(s.id)) ? t.actions.navigateBack : t.actions.navigateNext}
              </p>
              <div className="grid grid-cols-3 gap-2">
                {apps.map((app) => (
                  <button
                    key={app.id}
                    type="button"
                    title={t.actions.navigateWith(app.name)}
                    className="h-10 rounded-[var(--radius)] border border-line px-2 text-xs hover:bg-hover"
                    onClick={() => open(app.href)}
                  >
                    {app.name}
                  </button>
                ))}
              </div>
            </div>
          )}

          {compact && (
            <>
          <button type="button" className={`${button} mt-3`} onClick={onCopyText}>
            <CopyIcon />
            <span>{t.actions.copy}</span>
          </button>
          <button type="button" className={button} onClick={onShare}>
            <ExternalIcon />
            <span>{t.actions.share}</span>
          </button>
          <button type="button" className={button} disabled={reporting} onClick={onReport}>
            <ReportIcon />
            <span>{reporting ? t.actions.reportPreparing : t.actions.departureReport}</span>
          </button>
          <button type="button" className={button} onClick={onCopyLink}>
            <LinkIcon />
            <span>{t.actions.copyLink}</span>
          </button>
            </>
          )}
        </div>
      )}
    </Block>
  );
}
