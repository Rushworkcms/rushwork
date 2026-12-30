"use client";

import Link from "next/link";

import { ApiHeader } from "@/components/project/api-header";
import { aboutKeys } from "@/components/project/environment";
import { websiteStatus } from "@/components/project/websites";
import { SettingsGroup, SettingsItem } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { CopyRow } from "@/components/ui/copy-row";
import { useReady } from "@/components/ui/when";
import { count } from "@/lib/count";
import { perMinute, usualPerMinute } from "@/lib/key-limits";

const To = ({ href, children }) => (
  <Button asChild>
    <Link href={href}>{children}</Link>
  </Button>
);

const LOCALHOST = {
  production: "Refused for production. Development accepts it with every port.",
  staging: "Refused for staging. Development accepts it with every port.",
  development: "Accepted with every port, so you can build on your own computer.",
};
const SHOWN = 5;

function Keys({ base, environment, keys }) {
  const secret = keys.filter(({ kind }) => kind === "secret").length;
  const used = keys.flatMap(({ last_used_at }) => last_used_at ?? []).sort();
  return (
    <SettingsGroup title="Keys" description={`For ${environment}.`}>
      <SettingsItem
        name={keys.length ? count(keys.length, "key") : "No key yet"}
        text={
          keys.length
            ? aboutKeys({ secret, open: keys.length - secret, last_used_at: used.at(-1) })
            : "Each website or program needs one of its own."
        }
      >
        <To href={`${base}/keys`}>Open keys</To>
      </SettingsItem>
    </SettingsGroup>
  );
}

function Websites({ base, environment, websites }) {
  const open = <To href={`${base}/websites`}>Open websites</To>;
  const shown = websites.slice(0, SHOWN);
  const more = websites.length - shown.length;
  return (
    <SettingsGroup
      title="Allowed websites"
      description="Whose pages may read content in the browser. Others are refused."
    >
      {shown.length === 0 && (
        <SettingsItem name="No website yet" text="A program on your server needs none, only a secret key.">
          {open}
        </SettingsItem>
      )}
      {shown.map((website, index) => {
        const works = website.state === "verified";
        return (
          <SettingsItem
            key={website.id}
            name={`https://${website.host}`}
            text={
              works
                ? "Verified. This address only, without subdomains."
                : `${websiteStatus(website)[1]}, so its pages are refused.`
            }
          >
            {index === 0 && open}
          </SettingsItem>
        );
      })}
      {more > 0 && (
        <SettingsItem name={count(more, "more website")} text="The page of the websites shows all of them." />
      )}
      <SettingsItem name="http://localhost" text={LOCALHOST[environment]} />
    </SettingsGroup>
  );
}

/** Where content is read, by whom and how often, for one environment. `most` is the limit of the project. `keys` and `websites` are there only for those who may see them. */
export function ApiSettings({ project, base, environment, most, keys, websites }) {
  const address = `${useReady() ? window.location.origin : ""}/delivery/v1`;
  return (
    <>
      <ApiHeader project={project} base={base} current="api" />
      <SettingsGroup title="Delivery" description="Where websites ask for content.">
        <CopyRow name="Address" text="The key decides which project and environment answers." value={address} />
        <SettingsItem
          name={`Published content of ${environment}`}
          text="Drafts need a secret key that may read them. Nothing can be changed through this address."
        />
      </SettingsGroup>
      {keys && <Keys base={base} environment={environment} keys={keys} />}
      {websites && <Websites base={base} environment={environment} websites={websites} />}
      <SettingsGroup title="Limits" description="Too many requests get the answer 429 and the time to wait.">
        <SettingsItem
          name={`${perMinute(usualPerMinute(most))} requests a minute for each key`}
          text="You can lower it for a single key, or raise it up to the limit of the project."
        />
        <SettingsItem
          name={`${perMinute(most)} requests a minute for the whole project`}
          text="Set by the person who runs this server."
        >
          <To href={`${base}/usage`}>Open usage</To>
        </SettingsItem>
      </SettingsGroup>
      <SettingsGroup title="Documentation" description="Made from the code of the server, so it always fits.">
        {project.permissions.includes("content.read") && (
          <SettingsItem
            name="Try it here"
            text="The explorer shows every address with its parameters, answers and errors."
          >
            <To href={`${base}/explorer`}>Open explorer</To>
          </SettingsItem>
        )}
        <SettingsItem name="Read about it" text="With examples for common languages.">
          <To href="/docs/build/fetch-content">Open documentation</To>
        </SettingsItem>
        <SettingsItem name="OpenAPI file" text="For tools that build a client from it.">
          <Button asChild>
            {/* A file and no page, so the browser itself opens it. */}
            <a href="/docs/openapi.json">Open openapi.json</a>
          </Button>
        </SettingsItem>
      </SettingsGroup>
    </>
  );
}
