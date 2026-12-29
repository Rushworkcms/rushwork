import {
  ArchiveIcon,
  CheckCircleIcon,
  ClockIcon,
  FlaskIcon,
  GlobeIcon,
  LockIcon,
  MinusCircleIcon,
  WarningIcon,
  WrenchIcon,
  XCircleIcon,
} from "@phosphor-icons/react/ssr";

const TONES = {
  success: [CheckCircleIcon, "text-success"],
  warning: [WarningIcon, "text-warning"],
  danger: [XCircleIcon, "text-danger"],
  muted: [MinusCircleIcon, "text-muted"],
  wait: [ClockIcon, "text-muted"],
  archived: [ArchiveIcon, "text-muted"],
  suspended: [LockIcon, "text-warning"],
};

const ENVIRONMENTS = {
  production: [GlobeIcon, "Production"],
  staging: [FlaskIcon, "Staging"],
  development: [WrenchIcon, "Development"],
};

export function Environment({ kind }) {
  const [Icon, name] = ENVIRONMENTS[kind];
  return (
    <span className="inline-flex items-center gap-2 align-top">
      <Icon size={16} className="shrink-0 text-muted" aria-hidden="true" />
      {name}
    </span>
  );
}

/** The shape and the words carry the meaning. The color only helps. */
export function Status({ tone, children }) {
  const [Icon, color] = TONES[tone];
  return (
    <span className="inline-flex items-center gap-2 align-top">
      <Icon size={16} className={`shrink-0 ${color}`} aria-hidden="true" />
      {children}
    </span>
  );
}
