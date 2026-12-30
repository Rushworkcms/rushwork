/** The names of the environments, the most careful one first. */
export const PLACES = { production: "Production", staging: "Staging", development: "Development" };

export const ENVIRONMENT_TEXT = {
  production: "What your live website reads.",
  staging: "For checking content before it goes live.",
  development: "For building. A page on http://localhost can read it too.",
};

/** The environment that the lists of one project show. Each project has its own, because the cookie belongs to its address. */
export const ENVIRONMENT_COOKIE = "rushwork_environment";

/** `base` is the address of the project. The page has to be read again afterwards. */
export function rememberEnvironment(base, kind) {
  document.cookie = `${ENVIRONMENT_COOKIE}=${kind}; path=${base}; max-age=31536000; samesite=lax`;
}
