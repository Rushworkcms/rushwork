import Link from "next/link";
import { notFound } from "next/navigation";
import { ArrowLeftIcon, ArrowRightIcon } from "@phosphor-icons/react/ssr";

import { Endpoints } from "@/components/docs/endpoints";
import { components } from "@/components/docs/mdx";
import { OnThisPage } from "@/components/docs/on-this-page";
import { headingsOf, neighbours, source, trail } from "@/lib/docs";

async function find(params) {
  return source.getPage((await params).slug) ?? notFound();
}

export async function generateMetadata({ params }) {
  const { title, description } = (await find(params)).data;
  return { title, description };
}

/** Where the page belongs. On phones this is the only place that shows it while the menu is closed. */
function Trail({ steps }) {
  if (!steps?.length) return null;
  return (
    <nav aria-label="You are here" className="mb-3 text-sm text-muted">
      <ol className="flex flex-wrap items-center gap-x-2">
        {steps.map(({ name, url }, index) => (
          <li key={name} className="flex items-center gap-x-2">
            {index > 0 && <span aria-hidden="true">/</span>}
            {url ? (
              <Link href={url} className="rounded-md py-1 hover:text-foreground hover:underline pointer-coarse:py-3">
                {name}
              </Link>
            ) : (
              name
            )}
          </li>
        ))}
      </ol>
    </nav>
  );
}

export default async function DocsPage({ params }) {
  const page = await find(params);
  const { title, description, api } = page.data;
  const { toc, body: Text } = await page.data.load();
  const headings = headingsOf(toc, api);
  const { before, after } = neighbours(page.url);
  return (
    <div className="grid flex-1 xl:grid-cols-[minmax(0,1fr)_256px]">
      <div className="min-w-0">
        <article className="mx-auto w-full max-w-[760px] px-4 pt-8 pb-12 md:px-8 md:pt-10">
          <Trail steps={trail(page.url)} />
          <h1 className="text-3xl leading-[1.2] font-semibold tracking-[-0.02em]">{title}</h1>
          <p className="mt-2 text-lg text-muted">{description}</p>
          <OnThisPage headings={headings} inline />
          <Text components={components} />
          {api && <Endpoints group={api} />}
        </article>
        <nav aria-label="Before and after" className="border-t">
          <div className="mx-auto flex w-full max-w-[760px] flex-wrap justify-between gap-4 px-4 py-6 md:px-8">
            {[
              [before, "Before", ArrowLeftIcon, ""],
              [after, "Next", ArrowRightIcon, "ml-auto flex-row-reverse text-right"],
            ].map(
              ([to, word, Icon, className]) =>
                to && (
                  <Link key={word} href={to.url} className={`group flex items-center gap-3 rounded-md ${className}`}>
                    <Icon size={16} className="shrink-0 text-muted" aria-hidden="true" />
                    <span>
                      <span className="block text-sm text-muted">{word}</span>
                      <span className="font-medium group-hover:underline">{to.title}</span>
                    </span>
                  </Link>
                ),
            )}
          </div>
        </nav>
      </div>
      <OnThisPage headings={headings} />
    </div>
  );
}
