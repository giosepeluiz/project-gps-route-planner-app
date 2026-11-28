import type { ReactNode } from "react";

/** Ícones de traço único, mesmo peso, na grade de 20 px (como os do site). */
function Icon({ children, className = "size-[18px]" }: { children: ReactNode; className?: string }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 20 20"
      className={className}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </svg>
  );
}

export const LockIcon = ({ locked }: { locked: boolean }) => (
  <Icon>
    <rect x="4.5" y="9" width="11" height="7.5" rx="1.8" />
    {locked ? <path d="M7 9V6.5a3 3 0 0 1 6 0V9" /> : <path d="M7 9V6.5a3 3 0 0 1 5.6-1.5" />}
  </Icon>
);

export const CloseIcon = () => (
  <Icon>
    <path d="m5.5 5.5 9 9M14.5 5.5l-9 9" />
  </Icon>
);

export const ClockIcon = () => (
  <Icon>
    <circle cx="10" cy="10" r="6.5" />
    <path d="M10 6.5V10l2.4 1.6" />
  </Icon>
);

/** Bandeira de chegada: hora de chegada na parada. */
export const FlagIcon = ({ filled = false }: { filled?: boolean }) => (
  <Icon>
    <path d="M5 17.5V3" />
    <path d="M5 3.5h9l-2 3.25 2 3.25H5" fill={filled ? "currentColor" : "none"} fillOpacity={0.3} />
  </Icon>
);

export const ReportIcon = () => (
  <Icon>
    <path d="M6 3.5h6l3 3v10a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-12a1 1 0 0 1 1-1z" />
    <path d="M12 3.5v3h3M7.5 10h5M7.5 13h5" />
  </Icon>
);

export const CopyIcon = () => (
  <Icon>
    <rect x="7" y="7" width="9" height="9" rx="1.5" />
    <path d="M4 13V5.5A1.5 1.5 0 0 1 5.5 4H13" />
  </Icon>
);

export const LinkIcon = () => (
  <Icon>
    <path d="M8.5 11.5a3 3 0 0 0 4.2 0l2.3-2.3a3 3 0 0 0-4.2-4.2l-.8.8" />
    <path d="M11.5 8.5a3 3 0 0 0-4.2 0L5 10.8a3 3 0 0 0 4.2 4.2l.8-.8" />
  </Icon>
);

export const ExternalIcon = () => (
  <Icon>
    <path d="M8 5H5.5A1.5 1.5 0 0 0 4 6.5v8A1.5 1.5 0 0 0 5.5 16h8a1.5 1.5 0 0 0 1.5-1.5V12" />
    <path d="M11 4h5v5M16 4l-6 6" />
  </Icon>
);

export const NavigateIcon = () => (
  <Icon>
    <path d="M16 4 4.5 8.6l5 1.9 1.9 5z" />
  </Icon>
);

export const GripIcon = () => (
  <svg aria-hidden="true" viewBox="0 0 20 20" className="size-4" fill="currentColor">
    {[6, 10, 14].flatMap((y) => [7.5, 12.5].map((x) => <circle key={`${x}-${y}`} cx={x} cy={y} r="1.3" />))}
  </svg>
);

/** Xícara: pausa para descanso (mesmo desenho do site). */
export const CupIcon = () => (
  <Icon>
    <path d="M4 8h9v4a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4z" />
    <path d="M13 9h1.5a2 2 0 0 1 0 4H13" />
    <path d="M7 3.5c0 1 1 1 1 2M10 3.5c0 1 1 1 1 2" />
  </Icon>
);

export const PlusIcon = () => (
  <Icon>
    <path d="M10 4.5v11M4.5 10h11" />
  </Icon>
);

/** Alvo: "usar minha localização". */
export const LocateIcon = ({ busy = false }: { busy?: boolean }) => (
  <span className={busy ? "animate-pulse" : ""}>
    <Icon>
      <circle cx="10" cy="10" r="3.2" />
      <circle cx="10" cy="10" r="6.8" />
      <path d="M10 1.8v2.4M10 15.8v2.4M1.8 10h2.4M15.8 10h2.4" />
    </Icon>
  </span>
);

export function MenuIcon({ className }: { className?: string }) {
  return (
    <Icon className={className}>
      <path d="M3.5 5.5h13M3.5 10h13M3.5 14.5h13" />
    </Icon>
  );
}

// ---------- Ícones do gestor de rotas e da interface do computador ----------

export const SaveIcon = () => (
  <Icon>
    <path d="M5 3.5h8.4L16.5 6.6V15a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 15V5A1.5 1.5 0 0 1 5 3.5z" />
    <path d="M6.5 3.5v3.2h5.6V3.5M6.5 16.5v-4.4h7v4.4" />
  </Icon>
);

export const PlayIcon = () => (
  <Icon>
    <path d="M6.5 4.6v10.8a.6.6 0 0 0 .9.5l8.6-5.4a.6.6 0 0 0 0-1L7.4 4.1a.6.6 0 0 0-.9.5z" fill="currentColor" />
  </Icon>
);

export const GearIcon = () => (
  <Icon>
    <circle cx="10" cy="10" r="2.6" />
    <path d="M16.2 11.9a1.4 1.4 0 0 0 .3 1.5l.1.1a1.7 1.7 0 1 1-2.4 2.4l-.1-.1a1.4 1.4 0 0 0-1.5-.3 1.4 1.4 0 0 0-.9 1.3v.2a1.7 1.7 0 1 1-3.4 0v-.1a1.4 1.4 0 0 0-.9-1.3 1.4 1.4 0 0 0-1.5.3l-.1.1a1.7 1.7 0 1 1-2.4-2.4l.1-.1a1.4 1.4 0 0 0 .3-1.5 1.4 1.4 0 0 0-1.3-.9h-.2a1.7 1.7 0 1 1 0-3.4h.1a1.4 1.4 0 0 0 1.3-.9 1.4 1.4 0 0 0-.3-1.5l-.1-.1A1.7 1.7 0 1 1 5.8 3.7l.1.1a1.4 1.4 0 0 0 1.5.3h.1a1.4 1.4 0 0 0 .9-1.3v-.2a1.7 1.7 0 1 1 3.4 0v.1a1.4 1.4 0 0 0 .9 1.3 1.4 1.4 0 0 0 1.5-.3l.1-.1a1.7 1.7 0 1 1 2.4 2.4l-.1.1a1.4 1.4 0 0 0-.3 1.5v.1a1.4 1.4 0 0 0 1.3.9h.2a1.7 1.7 0 1 1 0 3.4h-.1a1.4 1.4 0 0 0-1.3.9z" />
  </Icon>
);

export const HelpIcon = () => (
  <Icon>
    <circle cx="10" cy="10" r="7.3" />
    <path d="M8 8a2.1 2.1 0 0 1 4.1.6c0 1.4-2.1 1.7-2.1 3M10 14.3v.1" />
  </Icon>
);

export const FolderIcon = () => (
  <Icon>
    <path d="M3.5 6.2A1.7 1.7 0 0 1 5.2 4.5h2.8l1.5 1.8h5.3a1.7 1.7 0 0 1 1.7 1.7v6a1.7 1.7 0 0 1-1.7 1.7H5.2a1.7 1.7 0 0 1-1.7-1.7z" />
  </Icon>
);

export const StarIcon = ({ filled = false }: { filled?: boolean }) => (
  <Icon>
    <path d="m10 3.4 2.1 4.3 4.7.7-3.4 3.3.8 4.7-4.2-2.2-4.2 2.2.8-4.7L3.2 8.4l4.7-.7z" fill={filled ? "currentColor" : "none"} />
  </Icon>
);

export const TrashIcon = () => (
  <Icon>
    <path d="M4.5 6h11M8 6V4.2h4V6M6 6l.6 9.2a1.2 1.2 0 0 0 1.2 1.1h4.4a1.2 1.2 0 0 0 1.2-1.1L14 6M8.4 9v4M11.6 9v4" />
  </Icon>
);

export const RestoreIcon = () => (
  <Icon>
    <path d="M4 10a6 6 0 1 0 1.9-4.4M4 4.2v3.4h3.4" />
  </Icon>
);

export const SearchIcon = () => (
  <Icon>
    <circle cx="9" cy="9" r="5" />
    <path d="m13 13 3.5 3.5" />
  </Icon>
);

export const EditIcon = () => (
  <Icon>
    <path d="M12.6 4.4a1.6 1.6 0 0 1 2.3 2.3L7.4 14.2l-3.2.8.8-3.2z" />
  </Icon>
);

export const SortIcon = () => (
  <Icon>
    <path d="M6.5 4v12M6.5 16l-2.6-2.6M6.5 16l2.6-2.6M13.5 16V4M13.5 4l-2.6 2.6M13.5 4l2.6 2.6" />
  </Icon>
);

/** Vassoura: limpar campo ou apagar de vez o que está na lixeira ("Otimizar"). */
export const BroomIcon = () => (
  <Icon>
    <path d="M16.2 3.8 10.8 9.2" />
    <path d="M8.7 7.5 12.5 11.3 8.9 16a1.3 1.3 0 0 1-1.9.1L4 13.1a1.3 1.3 0 0 1 .1-1.9z" />
    <path d="m5.8 14.6 1.9-1.9M7.4 15.9l1.8-1.8" />
  </Icon>
);

export const ListIcon = () => (
  <Icon>
    <path d="M7 5.5h9M7 10h9M7 14.5h9M3.7 5.5h.1M3.7 10h.1M3.7 14.5h.1" />
  </Icon>
);

export const ViewThumbnailsIcon = () => (
  <Icon>
    <rect x="3" y="3.5" width="14" height="8" rx="1.4" />
    <path d="m4.5 9.8 3.2-2.6 2.6 2 2.4-1.8 2.8 2.4M4 14.2h12M4 16.5h7.5" />
  </Icon>
);

export const ViewIconsIcon = () => (
  <Icon>
    <rect x="3.5" y="3.5" width="5.2" height="5.2" rx="1.2" />
    <rect x="11.3" y="3.5" width="5.2" height="5.2" rx="1.2" />
    <rect x="3.5" y="11.3" width="5.2" height="5.2" rx="1.2" />
    <rect x="11.3" y="11.3" width="5.2" height="5.2" rx="1.2" />
  </Icon>
);

export const ViewDetailsIcon = () => (
  <Icon>
    <rect x="3" y="3.5" width="14" height="13" rx="1.4" />
    <path d="M3 7.5h14M9.5 7.5v9M3 11.8h14" />
  </Icon>
);

export const ChevronSmallIcon = ({ open }: { open: boolean }) => (
  <Icon className={`size-3.5 transition-transform ${open ? "rotate-90" : ""}`}>
    <path d="m7.5 5.5 5 4.5-5 4.5" />
  </Icon>
);

export const RouteIcon = () => (
  <Icon>
    <circle cx="5" cy="5" r="1.8" />
    <circle cx="15" cy="15" r="1.8" />
    <path d="M6.8 5H12a2.5 2.5 0 0 1 0 5H8a2.5 2.5 0 0 0 0 5h5.2" />
  </Icon>
);

export const ShareIcon = () => (
  <Icon>
    <circle cx="15" cy="4.8" r="2" />
    <circle cx="5" cy="10" r="2" />
    <circle cx="15" cy="15.2" r="2" />
    <path d="m6.8 9 6.4-3.2M6.8 11l6.4 3.2" />
  </Icon>
);

export const CheckIcon = () => (
  <Icon>
    <path d="m4.8 10.6 3.4 3.4 7-7.6" />
  </Icon>
);

export const MaximizeIcon = () => (
  <Icon>
    <rect x="4" y="4" width="12" height="12" rx="1.6" />
  </Icon>
);

export const WindowRestoreIcon = () => (
  <Icon>
    <rect x="4" y="6.5" width="9.5" height="9.5" rx="1.4" />
    <path d="M6.8 6.5V5.2A1.2 1.2 0 0 1 8 4h6.8A1.2 1.2 0 0 1 16 5.2V12a1.2 1.2 0 0 1-1.2 1.2h-1.3" />
  </Icon>
);

export const PinIcon = ({ pinned = false }: { pinned?: boolean }) => (
  <Icon>
    <path
      d="M12.2 3.5 16.5 7.8l-1.8 1.8-.9-.4-2.6 2.6.4 2.4-1.3 1.3-3.1-3.1-3.2 3.2M9.6 10.4 7.2 12.8l-3-3 1.3-1.3 2.4.4 2.6-2.6-.4-.9z"
      fill={pinned ? "currentColor" : "none"}
      fillOpacity={pinned ? 0.22 : 0}
    />
  </Icon>
);

export const SpinnerIcon = ({ className = "size-4 animate-spin" }: { className?: string }) => (
  <svg aria-hidden="true" viewBox="0 0 20 20" className={className} fill="none">
    <circle cx="10" cy="10" r="7" stroke="currentColor" strokeOpacity="0.25" strokeWidth="2.2" />
    <path d="M17 10a7 7 0 0 0-7-7" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
  </svg>
);
