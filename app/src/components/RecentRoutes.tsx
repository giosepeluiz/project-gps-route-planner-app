import type { Messages } from "../i18n";
import type { RouteSummary } from "../lib/engine";
import { routeTitle } from "../lib/library";
import { Block, type BlockFrame } from "./Block";
import { ListIcon, StarIcon } from "./icons";

interface Props {
  frame?: BlockFrame;
  t: Messages;
  /** As últimas rotas salvas (até 10), mais recentes primeiro. */
  recent: RouteSummary[];
  /** Id da rota que está aberta no planejador (ganha destaque). */
  currentId: string | null;
  onOpen: (id: string) => void;
  onOpenManager: () => void;
}

/**
 * Bloco no canto da tela com as últimas 10 rotas salvas, bem resumidas ("Origem → 3 paradas →
 * Destino"), e o botão que abre o gestor de rotas. Só lê do banco local.
 */
export function RecentRoutes({ frame, t, recent, currentId, onOpen, onOpenManager }: Props) {
  const L = t.library;
  return (
    <Block id="rotas" frame={frame} title={L.recentTitle} summary={recent.length > 0 ? L.count(recent.length) : ""}>
      {recent.length === 0 ? (
        <p className="text-compact text-muted">{L.recentEmpty}</p>
      ) : (
        <ul className="-mx-1 flex flex-col">
          {recent.map((route) => {
            const title = routeTitle(route, t.common.stops, L.roundBack);
            const label = title.nickname !== "" ? `${title.nickname} · ${title.line}` : title.line;
            return (
              <li key={route.id}>
                <button
                  type="button"
                  onClick={() => onOpen(route.id)}
                  title={label}
                  aria-current={route.id === currentId}
                  className={`flex w-full items-center gap-2 rounded-[var(--radius)] px-2 py-1.5 text-left text-compact hover:bg-hover ${
                    route.id === currentId ? "bg-accent/10 text-accent" : ""
                  }`}
                >
                  {route.favorite && (
                    <span className="shrink-0 text-amber-500">
                      <StarIcon filled />
                    </span>
                  )}
                  <span className="min-w-0 flex-1 truncate">
                    {title.nickname !== "" && <span className="font-medium">{title.nickname} · </span>}
                    <span className={title.nickname !== "" ? "text-muted" : ""}>{title.line}</span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      <button
        type="button"
        onClick={onOpenManager}
        className="mt-2 flex h-9 w-full items-center justify-center gap-2 rounded-[var(--radius)] border border-line-strong text-compact font-medium text-ink-2 hover:bg-hover"
      >
        <ListIcon />
        {L.openManager}
      </button>
    </Block>
  );
}
