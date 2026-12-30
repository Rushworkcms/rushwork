import api from "../../../../../content/openapi.json";

export const dynamic = "force-static";

/** The whole description of the API, for programs that build a client from it. */
export const GET = () => Response.json(api);
