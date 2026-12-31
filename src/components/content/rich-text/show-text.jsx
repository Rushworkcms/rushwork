"use client";

import { useEffect, useState } from "react";
import { ImageIcon, QuotesIcon } from "@phosphor-icons/react";

import { cn } from "@/lib/cn";
import { get } from "@/lib/api-client";
import { pictureAt } from "@/lib/media";
import { blocksOf, isLink } from "@/lib/rich-text";

/** A picture of Media by its ID. `media` is `undefined` while it loads and `null` when the file is gone. */
export function useMedia(base, id) {
  const [read, setRead] = useState({});
  useEffect(() => {
    if (!id) return;
    let current = true;
    get(`${base}/media?ids=${id}`).then(({ data }) => {
      if (current && data) setRead({ id, media: data.media[0] ?? null });
    });
    return () => {
      current = false;
    };
  }, [base, id]);
  return read.id === id ? read.media : undefined;
}

export function PictureFrame({ media }) {
  if (media?.url) {
    return (
      <img
        src={pictureAt(media, 800)}
        alt={Object.values(media.descriptions)[0] ?? ""}
        width={media.width}
        height={media.height}
        loading="lazy"
        className="h-auto max-h-96 w-auto max-w-full rounded-md"
      />
    );
  }
  return (
    <div className="grid min-h-40 place-content-center justify-items-center gap-1.5 rounded-md border bg-background p-4 text-sm text-muted">
      <ImageIcon size={28} aria-hidden="true" />
      {media === undefined ? "Loading the picture" : (media?.name ?? "The file is gone")}
    </div>
  );
}

function Pieces({ of }) {
  return of.map(({ text, bold, italic, strike, code, link }, index) => {
    let shown = text;
    if (code) shown = <code>{shown}</code>;
    if (strike) shown = <s>{shown}</s>;
    if (italic) shown = <i>{shown}</i>;
    if (bold) shown = <b>{shown}</b>;
    if (link && isLink(link)) {
      // An address without a website in front belongs to the website, so it leads nowhere from here.
      shown = /^https?:/i.test(link) ? (
        <a href={link} target="_blank" rel="noreferrer noopener">
          {shown}
        </a>
      ) : (
        <u title={link}>{shown}</u>
      );
    }
    return <span key={index}>{shown}</span>;
  });
}

function Items({ items, style, start }) {
  const List = style === "ordered" ? "ol" : "ul";
  return (
    <List className={cn("rt-list", `rt-${style}`)} start={start}>
      {items.map(({ content, meta, style: below, items: inner = [] }, index) => (
        <li key={index}>
          <div className="rt-item">
            {style === "checklist" && (
              <input
                type="checkbox"
                checked={meta?.checked ?? false}
                disabled
                aria-label={meta?.checked ? "Done" : "Open"}
              />
            )}
            <div className="rt-text">
              <Pieces of={content} />
            </div>
          </div>
          {inner.length > 0 && <Items items={inner} style={below ?? style} />}
        </li>
      ))}
    </List>
  );
}

function Picture({ base, data }) {
  return (
    <>
      <PictureFrame media={useMedia(base, data.media)} />
      {data.caption?.length > 0 && (
        <p className="rt-text rt-caption">
          <Pieces of={data.caption} />
        </p>
      )}
    </>
  );
}

function Block({ base, type, data }) {
  switch (type) {
    case "paragraph":
      return (
        <p className="rt-text">
          <Pieces of={data.text} />
        </p>
      );
    case "header":
      return (
        <div className={`rt-text rt-heading-${data.level}`}>
          <Pieces of={data.text} />
        </div>
      );
    case "list":
      return <Items items={data.items} style={data.style} start={data.meta?.start} />;
    case "quote":
      return (
        <div className="rt-quote">
          <QuotesIcon size={20} aria-hidden="true" className="absolute top-1 left-0 text-muted" />
          <p className="rt-text">
            <Pieces of={data.text} />
          </p>
          {data.caption?.length > 0 && (
            <p className="rt-text rt-caption">
              <Pieces of={data.caption} />
            </p>
          )}
        </div>
      );
    case "image":
      return <Picture base={base} data={data} />;
    case "table": {
      const [head, ...rows] = data.withHeadings ? data.content : [null, ...data.content];
      return (
        <table className="rt-table">
          {head && (
            <thead>
              <tr>
                {head.map((cell, index) => (
                  <th key={index} scope="col">
                    <Pieces of={cell} />
                  </th>
                ))}
              </tr>
            </thead>
          )}
          <tbody>
            {rows.map((row, line) => (
              <tr key={line}>
                {row.map((cell, index) => (
                  <td key={index}>
                    <Pieces of={cell} />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      );
    }
    case "code":
      return (
        <pre className="rt-code" tabIndex={0} aria-label="Code">
          {data.code}
        </pre>
      );
    default:
      return <hr />;
  }
}

/** The text without the editor, for reading. */
export function ShowText({ base, value }) {
  const blocks = blocksOf(value);
  if (!blocks.length) return <p className="rt-text text-muted">Empty</p>;
  return blocks.map(({ id, type, data }) => (
    <div key={id} className="rt-block">
      <Block base={base} type={type} data={data} />
    </div>
  ));
}
