"use client";

import Link from "next/link";

import { Bar, useBulk } from "@/components/content/media-chosen";
import { TrashActions } from "@/components/content/media-file";
import { MediaPicture } from "@/components/content/media-picture";
import { useKeptPlace, useMedia, useMediaQuestions } from "@/components/content/media-space";
import { PageTitle } from "@/components/layout/beside";
import { News } from "@/components/layout/page";
import { Button } from "@/components/ui/button";
import { DataTable, NarrowOnly } from "@/components/ui/data-table";
import { Question } from "@/components/ui/question";
import { RowName } from "@/components/ui/row-actions";
import { TextLink } from "@/components/ui/text-link";
import { SearchField, Toolbar, withFilters } from "@/components/ui/toolbar";
import { Day } from "@/components/ui/when";
import { count } from "@/lib/count";
import { factsOf, fileAt, listAt, MOST_AT_ONCE, pathOf } from "@/lib/media";

const COLUMNS = [
  { name: "Name", width: "w-[34%] @max-3xl:w-auto" },
  { name: "Was in", wide: true },
  { name: "Erased on", wide: true },
  { name: "Actions", quiet: true, width: "w-px" },
];

/** What was deleted in the last 30 days. `open` is the file whose details stand beside the list. */
export function MediaTrash({ list, filters, open }) {
  const { base, tree, may, news, setNews, chosen, setChosen, setShowsTree } = useMedia();
  const questions = useMediaQuestions();
  const at = listAt(base, { trash: true });
  const kept = useKeptPlace(listAt(base, { trash: true, ...filters }));
  const files = chosen.place === at ? chosen.files : [];
  const bulk = useBulk(files);
  const { media, more } = list;
  const mayChange = may("media.delete");
  const choose = (next) => setChosen({ place: at, files: next.slice(0, MOST_AT_ONCE) });
  const are = (many) => (many === 1 ? "is" : "are");
  const whereOf = ({ folder }) =>
    pathOf(tree.folders, folder)
      .map(({ name }) => name)
      .join(" / ") || "No folder";

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {!open && <News news={news} />}
      <div className="flex flex-wrap items-end justify-between gap-4 px-edge pt-5 pb-4">
        <div className="max-w-[640px]">
          <PageTitle>Trash</PageTitle>
          <p className="mt-1 text-muted">
            Files stay here for 30 days and are then erased. Nobody can open them by address. Until then they count
            toward the storage of this project.
          </p>
        </div>
        <Button size="compact" className="lg:hidden" onClick={() => setShowsTree(true)}>
          Folders
        </Button>
      </div>
      <Toolbar at={(values) => withFilters(at, values)}>
        <SearchField key={filters.q} label="Search the trash" name="q" defaultValue={filters.q ?? ""} />
      </Toolbar>
      <div {...kept} data-scrolls className="min-h-0 flex-1 border-t lg:overflow-y-auto">
        {media.length ? (
          <DataTable
            label="Trash"
            columns={COLUMNS}
            rows={media.map((file) => ({
              id: file.id,
              open: file.id === open,
              chosen: files.some(({ id }) => id === file.id),
              cells: [
                <div key="name" className="flex items-center gap-2">
                  {mayChange && (
                    <label className="-ml-2 grid size-9 shrink-0 cursor-pointer place-items-center pointer-coarse:size-11">
                      <input
                        type="checkbox"
                        aria-label={`Choose ${file.name}`}
                        checked={files.some(({ id }) => id === file.id)}
                        onChange={({ target }) =>
                          choose(target.checked ? [...files, file] : files.filter(({ id }) => id !== file.id))
                        }
                        className="size-5 accent-foreground"
                      />
                    </label>
                  )}
                  {/* On the narrowest phones, its place goes to the name. */}
                  <span className="max-[359px]:hidden">
                    <MediaPicture media={file} />
                  </span>
                  <RowName
                    href={fileAt(base, file.id, { trash: true, ...filters })}
                    open={file.id === open}
                    name={file.name}
                    under={factsOf(file)}
                    link={{ "data-file": file.id, scroll: false }}
                  >
                    <NarrowOnly>
                      Erased on <Day at={file.erase_at} />
                    </NarrowOnly>
                  </RowName>
                </div>,
                <span key="folder" className="wrap-anywhere">
                  {whereOf(file)}
                </span>,
                <Day key="erased" at={file.erase_at} />,
                mayChange ? <TrashActions key="actions" file={file} questions={questions} inRow /> : null,
              ],
            }))}
          />
        ) : (
          <p className="flex flex-wrap items-center gap-3 px-edge py-6 text-muted">
            {filters.q
              ? `No name in the trash has "${filters.q}" in it.`
              : filters.after
                ? "There is nothing after this."
                : "The trash is empty."}
            {(filters.q || filters.after) && <TextLink href={at}>Show the whole trash</TextLink>}
          </p>
        )}
        {(more || filters.after) && (
          <nav aria-label="Pages" className="flex flex-wrap gap-3 px-edge py-5">
            {filters.after && (
              <Button asChild size="compact">
                <Link href={withFilters(at, { q: filters.q })}>First page</Link>
              </Button>
            )}
            {more && (
              <Button asChild size="compact">
                <Link href={withFilters(at, { q: filters.q, after: media.at(-1).id })}>Next page</Link>
              </Button>
            )}
          </nav>
        )}
      </div>
      {files.length > 0 &&
        (bulk.asking ? (
          <section
            aria-label="Chosen files"
            className="sticky bottom-0 z-1 shrink-0 border-t bg-background px-edge py-4"
          >
            <Question
              title={`Delete ${count(files.length, "file")} for good?`}
              text="The files and their earlier versions are erased. Nobody can bring them back."
              yes="Delete for good"
              working="Deleting..."
              onNo={bulk.close}
              onYes={() => bulk.run("erase", {}, (gone, many) => `${gone} ${are(many)} erased.`)}
            />
          </section>
        ) : (
          <Bar files={files} onClear={() => choose([])}>
            <Button
              size="compact"
              onClick={async () => {
                const problem = await bulk.run("restore", {}, (back, many) => `${back} ${are(many)} back.`);
                if (problem) setNews({ tone: "danger", text: problem });
              }}
            >
              Restore
            </Button>
            <Button size="compact" variant="danger" onClick={(event) => bulk.ask("erase", event)}>
              Delete for good
            </Button>
          </Bar>
        ))}
    </div>
  );
}
