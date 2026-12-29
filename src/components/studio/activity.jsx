import Link from "next/link";
import {
  CheckCircleIcon,
  DevicesIcon,
  EnvelopeSimpleIcon,
  KeyIcon,
  LinkBreakIcon,
  LinkIcon,
  ProhibitIcon,
  ShieldCheckIcon,
  ShieldSlashIcon,
  SignOutIcon,
  UserIcon,
} from "@phosphor-icons/react/ssr";

import { PageHeader, Section } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { When } from "@/components/ui/when";

const GOOD = "text-success";
const LOOK = "text-warning";
const CALM = "text-muted";

// The fixed words of the server, in the order of its list.
const ACTIONS = {
  "installation.set_up": [UserIcon, CALM, "Installation set up"],
  "installation.sign_in_page_changed": [UserIcon, CALM, "Sign-in page changed"],
  "account.created": [UserIcon, CALM, "Account created"],
  "account.renamed": [UserIcon, CALM, "Name changed"],
  "account.suspended": [ProhibitIcon, LOOK, "Account closed by someone who runs the server"],
  "account.opened": [CheckCircleIcon, CALM, "Account opened again by someone who runs the server"],
  "sign_in.succeeded": [CheckCircleIcon, GOOD, "Signed in"],
  "sign_in.with_code": [CheckCircleIcon, GOOD, "Signed in with a two-step code"],
  "sign_in.with_recovery_code": [CheckCircleIcon, GOOD, "Signed in with a recovery code"],
  "sign_in.with_passkey": [CheckCircleIcon, GOOD, "Signed in with a passkey"],
  "sign_in.with_connected_account": [CheckCircleIcon, GOOD, "Signed in with a connected account"],
  "sign_in.refused": [ProhibitIcon, LOOK, "Sign-in refused: wrong password or passkey, or a pause after several"],
  "sign_in.code_refused": [ProhibitIcon, LOOK, "Sign-in refused: right password, wrong code"],
  "sign_out.succeeded": [SignOutIcon, CALM, "Signed out"],
  "devices.signed_out": [DevicesIcon, CALM, "Another device signed out"],
  "devices.others_signed_out": [DevicesIcon, CALM, "All other devices signed out"],
  "devices.signed_out_on_server": [DevicesIcon, LOOK, "All devices signed out by someone who runs the server"],
  "check.succeeded": [CheckCircleIcon, CALM, "Confirmed again before a change"],
  "check.refused": [ProhibitIcon, LOOK, "Confirmation refused: wrong password, code or passkey"],
  "two_step.turned_on": [ShieldCheckIcon, CALM, "Two-step codes turned on"],
  "two_step.app_replaced": [ShieldCheckIcon, CALM, "Authenticator app replaced"],
  "two_step.turned_off": [ShieldSlashIcon, LOOK, "Two-step codes turned off"],
  "two_step.reset_on_server": [ShieldSlashIcon, LOOK, "Two-step codes removed by someone who runs the server"],
  "recovery_codes.renewed": [KeyIcon, CALM, "New recovery codes made"],
  "passkey.added": [KeyIcon, CALM, "Passkey added"],
  "passkey.removed": [KeyIcon, CALM, "Passkey removed"],
  "connected_account.added": [LinkIcon, CALM, "Account at a provider connected"],
  "connected_account.removed": [LinkBreakIcon, CALM, "Account at a provider disconnected"],
  "password.changed": [KeyIcon, CALM, "Password changed"],
  "password.reset": [KeyIcon, CALM, "Password changed with an email link"],
  "password.reset_requested": [KeyIcon, CALM, "Link for a new password requested"],
  "email.confirmed": [EnvelopeSimpleIcon, CALM, "Email confirmed"],
  "email.change_requested": [EnvelopeSimpleIcon, CALM, "Email change requested"],
  "email.change_stopped": [EnvelopeSimpleIcon, CALM, "Email change stopped"],
  "email.changed": [EnvelopeSimpleIcon, CALM, "Email changed"],
};

const COLUMNS = [
  { name: "What happened" },
  { name: "Device", wide: true },
  { name: "Address", wide: true },
  { name: "When" },
];

export function Activity({ events, more, older }) {
  const rows = events.map(({ id, at, action, device, address }) => {
    const [Icon, color, words] = ACTIONS[action] ?? [UserIcon, CALM, "Account changed"];
    return {
      id,
      cells: [
        <div key="what" className="flex items-start gap-2.5">
          <Icon size={16} className={`mt-[3px] shrink-0 ${color}`} aria-hidden="true" />
          <span>
            <span className="block font-medium">{words}</span>
            <NarrowOnly>
              {device}, {address}
            </NarrowOnly>
          </span>
        </div>,
        device,
        <span key="address" className="break-all tabular-nums">
          {address}
        </span>,
        <span key="when" className="text-muted">
          <When at={at} />
        </span>,
      ],
    };
  });
  return (
    <>
      <PageHeader
        title="Security activity"
        description="Sign-ins and changes to your account. Nobody can edit this list."
      />
      <Section>
        {rows.length ? (
          <DataTable label="Security activity" columns={COLUMNS} rows={rows} />
        ) : (
          <p className="px-4 py-6 text-muted md:px-8">There is nothing older than this.</p>
        )}
      </Section>
      {(more || older) && (
        <nav aria-label="Pages" className="flex flex-wrap gap-3 px-4 py-5 md:px-8">
          {older && (
            <Button asChild>
              <Link href="/account/activity">Newest</Link>
            </Button>
          )}
          {more && (
            <Button asChild>
              <Link href={`/account/activity?before=${events.at(-1).id}`}>Older</Link>
            </Button>
          )}
        </nav>
      )}
    </>
  );
}
