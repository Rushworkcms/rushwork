// What a fresh check of password and code is for. Only these places can be reached from it.
export const PURPOSES = {
  password: { to: "/account/security?open=password", onlyWithCodes: true },
  email: { to: "/account/profile?open=email", onlyWithCodes: true },
  app: { to: "/account/security/authenticator" },
  codes: { to: "/account/security/recovery-codes" },
  passkey: { to: "/account/security?open=passkey" },
  off: { to: "/account/security?open=off" },
};

export const confirmPath = (purpose) => `/account/security/confirm?for=${purpose}`;

/** Where a button leads: straight to its page, or first to the check when the last one is too old. */
export function sensitivePath(purpose, security) {
  const { to, onlyWithCodes } = PURPOSES[purpose];
  const enough = security.checked || (onlyWithCodes && !security.two_step.added_at);
  return enough ? to : confirmPath(purpose);
}

/** The same check for a project, the server or a question of the security page. `at` is the page to come back to, with its question open again. */
export const confirmAt = (at) => `/account/security/confirm?at=${encodeURIComponent(at)}`;

export const mayReturnTo = (path) =>
  /^(\/account\/security|\/(projects|installation)(\/[\w/-]+)?)(\?ask=[\w-]+)?$/.test(path);

/** Where "Back without a change" leads. A page that asks before it shows anything would only send the person here again, so its list comes instead. */
export const backFrom = (at) => at.split("?")[0].replace(/\/(new|[^/]+\/limits)$/, "");
