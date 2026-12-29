import { Code } from "@/components/docs/mdx";
import { exampleAnswer, exampleRequest, forApps } from "@/lib/api-examples";
import { answersOf, bodyOf, endpointId, endpointsOf, fieldsOf } from "@/lib/api-reference";

/** Text of the server with `code` in backquotes. */
function Words({ children }) {
  return String(children)
    .split("`")
    .map((part, index) =>
      index % 2 ? (
        <code key={index} className="docs-code">
          {part}
        </code>
      ) : (
        part
      ),
    );
}

function Fields({ fields, answer }) {
  return (
    <ul className="divide-y border-y">
      {fields.map(({ name, type, needed, text, inside }) => (
        <li key={name} className="py-2.5">
          <p className="wrap-anywhere">
            <code className="docs-code">{name}</code> <span className="text-sm text-muted">{type}</span>
            {!needed && !answer && <span className="text-sm text-muted">, optional</span>}
          </p>
          {text && (
            <p className="mt-1 text-muted">
              <Words>{text}</Words>
            </p>
          )}
          {inside.length > 0 && (
            <div className="mt-2 pl-5">
              <Fields fields={inside} answer={answer} />
            </div>
          )}
        </li>
      ))}
    </ul>
  );
}

function Part({ title, children }) {
  return (
    <>
      <h3 className="mt-5 mb-2 font-medium">{title}</h3>
      {children}
    </>
  );
}

export function Endpoints({ group }) {
  return endpointsOf(group).map((endpoint) => {
    const { method, path, summary, description, parameters = [], requestBody } = endpoint;
    const answers = answersOf(endpoint);
    const good = answers.filter(({ status }) => status < "400");
    const id = endpointId(endpoint);
    return (
      <section key={id} aria-labelledby={id} className="mt-10 border-t pt-8">
        <h2 id={id} className="scroll-mt-20 text-xl leading-[1.3] font-semibold">
          {summary}
        </h2>
        <p className="mt-3 rounded-md bg-subtle px-4 py-2.5 font-mono text-sm wrap-anywhere">
          <strong className="font-medium">{method}</strong> {path}
        </p>
        {description && (
          <p className="mt-3">
            <Words>{description}</Words>
            {forApps(endpoint) && " An app can use this too."}
          </p>
        )}
        {parameters.length > 0 && (
          <Part title="In the address">
            <Fields
              fields={parameters.map(({ name, required, description, schema }) => ({
                ...fieldsOf({ properties: { [name]: { ...schema, description } } })[0],
                needed: required,
              }))}
            />
          </Part>
        )}
        {requestBody && (
          <Part title="Send">
            <Fields fields={fieldsOf(bodyOf(requestBody))} />
          </Part>
        )}
        <Code title="Example request">{exampleRequest(endpoint)}</Code>
        {good.map(({ status, text, schema }) => (
          <Part key={status} title={`Answer ${status}`}>
            {text && (
              <p className="mb-2 text-muted">
                <Words>{text}</Words>
              </p>
            )}
            {schema && <Fields fields={fieldsOf(schema)} answer />}
            {schema && <Code title="Example answer">{exampleAnswer(schema)}</Code>}
          </Part>
        ))}
        {answers.length > good.length && (
          <Part title="Errors">
            <ul className="space-y-1.5">
              {answers
                .filter(({ status }) => status >= "400")
                .map(({ status, text }) => (
                  <li key={status} className="flex gap-3">
                    <code className="docs-code shrink-0 self-start">{status}</code>
                    <span>
                      <Words>{text || (status === "404" ? "Not there, or not yours to see" : "See errors")}</Words>
                    </span>
                  </li>
                ))}
            </ul>
          </Part>
        )}
      </section>
    );
  });
}
