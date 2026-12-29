import { ArchiveIcon, CheckCircleIcon, ClockIcon, WarningIcon, XCircleIcon } from "@phosphor-icons/react/ssr";

const TONES = {
  success: [CheckCircleIcon, "text-success"],
  wait: [ClockIcon, "text-warning"],
  warning: [WarningIcon, "text-warning"],
  danger: [XCircleIcon, "text-danger"],
  archived: [ArchiveIcon, "text-muted"],
};

/** One sentence with an icon. `role` is "alert" for a problem and "status" for news. */
export function Note({ tone, role, className = "", children }) {
  const [Icon, color] = TONES[tone];
  return (
    <div role={role} className={`flex items-start gap-2.5 ${className}`}>
      <Icon size={16} className={`mt-[3px] shrink-0 ${color}`} aria-hidden="true" />
      <div className="min-w-0">{children}</div>
    </div>
  );
}
