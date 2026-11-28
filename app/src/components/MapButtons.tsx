import type { ReactNode } from "react";

interface Props {
  /** Viagem em andamento: "Girar" (e "Centralizar" quando fora do centro) à esquerda; Configurações e Ajuda à direita. */
  trip: boolean;
  /** Direção da viagem para cima (bússola). */
  headingUp: boolean;
  onToggleHeadingUp: () => void;
  /** Mapa movido livremente na viagem: exibe o botão "Centralizar" ao lado da bússola. */
  offCenter?: boolean;
  onRecenter?: () => void;
  onShare: () => void;
  onNewRoute: () => void;
  onSettings: () => void;
  onHelp: () => void;
  /** Há rota para compartilhar? */
  canShare: boolean;
  labels: { rotate: string; recenter: string; share: string; newRoute: string; settings: string; help: string };
}

const base =
  "pointer-events-auto grid size-12 place-items-center text-ink-2 hover:text-accent active:bg-hover";

function Svg({ children, className = "size-6", style }: { children: ReactNode; className?: string; style?: React.CSSProperties }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className={className} fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" style={style}>
      {children}
    </svg>
  );
}

const ShareIcon = () => (
  <Svg>
    <circle cx="18" cy="5.5" r="2.5" />
    <circle cx="6" cy="12" r="2.5" />
    <circle cx="18" cy="18.5" r="2.5" />
    <path d="M8.2 10.8l7.6-4.1M8.2 13.2l7.6 4.1" />
  </Svg>
);
const NewRouteIcon = () => (
  <Svg>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 8v8M8 12h8" />
  </Svg>
);
const GearIcon = () => (
  <Svg>
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.7 1.7 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.7 1.7 0 00-1.8-.3 1.7 1.7 0 00-1 1.5V21a2 2 0 11-4 0v-.1a1.7 1.7 0 00-1.1-1.5 1.7 1.7 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.7 1.7 0 00.3-1.8 1.7 1.7 0 00-1.5-1H3a2 2 0 110-4h.1a1.7 1.7 0 001.5-1.1 1.7 1.7 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.7 1.7 0 001.8.3h0a1.7 1.7 0 001-1.5V3a2 2 0 114 0v.1a1.7 1.7 0 001 1.5h0a1.7 1.7 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.7 1.7 0 00-.3 1.8v0a1.7 1.7 0 001.5 1H21a2 2 0 110 4h-.1a1.7 1.7 0 00-1.5 1z" />
  </Svg>
);
const HelpIcon = () => (
  <Svg>
    <circle cx="12" cy="12" r="9" />
    <path d="M9.5 9.5a2.6 2.6 0 015 .9c0 1.7-2.5 2.1-2.5 3.6M12 17.2v.1" />
  </Svg>
);

const RecenterIcon = () => (
  <Svg className="size-5">
    <circle cx="12" cy="12" r="3.5" fill="currentColor" stroke="none" />
    <circle cx="12" cy="12" r="7.5" />
    <path d="M12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22" />
  </Svg>
);

function Compass({ headingUp }: { headingUp: boolean }) {
  return (
    <Svg style={{ transform: headingUp ? "rotate(0deg)" : "rotate(45deg)", transition: "transform .3s" }}>
      <path d="M12 3.5l4 9H8z" fill={headingUp ? "currentColor" : "none"} />
      <path d="M12 20.5l-4-8h8z" />
    </Svg>
  );
}

/**
 * Botões sobre o mapa no celular: fora da viagem, uma coluna à direita com Compartilhar,
 * Nova rota (+), Configurações e Ajuda; na viagem, "Girar" (e "Centralizar" ao mover o mapa)
 * à esquerda e Configurações e Ajuda à direita.
 */
export function MapButtons({
  trip,
  headingUp,
  onToggleHeadingUp,
  offCenter = false,
  onRecenter,
  onShare,
  onNewRoute,
  onSettings,
  onHelp,
  canShare,
  labels,
}: Props) {
  const button = (key: string, label: string, onClick: () => void, icon: ReactNode, extra = "") => (
    <button key={key} type="button" aria-label={label} title={label} onClick={onClick} className={`${base} ${extra}`}>
      {icon}
    </button>
  );
  const group = "glass pointer-events-auto overflow-hidden rounded-[var(--radius)] border border-line shadow-panel";

  if (trip) {
    return (
      <>
        <div className="absolute left-4 top-4 z-20 flex items-center gap-2">
          <div className={group}>
            <button
              type="button"
              aria-pressed={headingUp}
              aria-label={labels.rotate}
              title={labels.rotate}
              onClick={onToggleHeadingUp}
              className={base}
            >
              <Compass headingUp={headingUp} />
            </button>
          </div>
          {offCenter && onRecenter && (
            <button
              type="button"
              aria-label={labels.recenter}
              title={labels.recenter}
              onClick={onRecenter}
              className={`${group} flex h-12 items-center gap-1.5 px-3.5 text-sm font-semibold text-accent hover:bg-hover active:bg-hover`}
            >
              <RecenterIcon />
              <span>{labels.recenter}</span>
            </button>
          )}
        </div>
        <div className="absolute right-4 top-4 z-20 flex">
          <div className={`${group} flex divide-x divide-line`}>
            {button("settings", labels.settings, onSettings, <GearIcon />)}
            {button("help", labels.help, onHelp, <HelpIcon />)}
          </div>
        </div>
      </>
    );
  }
  return (
    <div className="absolute right-4 top-4 z-20 flex flex-col">
      <div className={`${group} flex flex-col divide-y divide-line`}>
        {canShare && button("share", labels.share, onShare, <ShareIcon />)}
        {button("new", labels.newRoute, onNewRoute, <NewRouteIcon />)}
        {button("settings", labels.settings, onSettings, <GearIcon />)}
        {button("help", labels.help, onHelp, <HelpIcon />)}
      </div>
    </div>
  );
}
