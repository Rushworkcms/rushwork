"use client";

import { useState } from "react";
import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import {
  ArrowClockwiseIcon,
  ArrowCounterClockwiseIcon,
  CaretDownIcon,
  CodeBlockIcon,
  CodeIcon,
  LinkSimpleIcon,
  ListBulletsIcon,
  ListNumbersIcon,
  MinusIcon,
  QuotesIcon,
  TextBIcon,
  TextItalicIcon,
  TextStrikethroughIcon,
} from "@phosphor-icons/react";
import { Toolbar } from "radix-ui";

import { Button } from "@/components/ui/button";
import { Field } from "@/components/ui/field";
import { problemText } from "@/lib/shapes";

const EXTENSIONS = [
  StarterKit.configure({
    heading: { levels: [2, 3, 4] },
    underline: false,
    // Links are written in the field below the toolbar. A click in the text must not leave the page.
    link: { openOnClick: false, autolink: false, protocols: ["mailto", "tel"], HTMLAttributes: { target: null } },
    dropcursor: { color: "currentColor", class: "text-foreground" },
  }),
];
const EMPTY = { type: "doc", content: [{ type: "paragraph" }] };
const LEVELS = [
  ["0", "Text"],
  ["2", "Heading 2"],
  ["3", "Heading 3"],
  ["4", "Heading 4"],
];
const LINK = /^(https?:\/\/[^\s\\]+|mailto:\S+|tel:\S+|\/(?!\/)[^\s\\]*|#\S*)$/i;

function Tool({ label, icon: Icon, active, ...props }) {
  return (
    <Toolbar.Button asChild aria-label={label} title={label} aria-pressed={active} {...props}>
      <Button variant="ghost" size="icon" className="aria-pressed:bg-selected aria-pressed:text-foreground">
        <Icon size={16} aria-hidden="true" />
      </Button>
    </Toolbar.Button>
  );
}

/** Writes the JSON that the server allows. `onChange` gets `undefined` when nothing is written. */
export function RichText({ id, label, hint, problem, value, disabled, onChange }) {
  const [linking, setLinking] = useState(null);
  const described = [hint && `${id}-hint`, problem && `${id}-problem`].filter(Boolean).join(" ");
  const editor = useEditor({
    extensions: EXTENSIONS,
    content: value ?? EMPTY,
    editable: !disabled,
    immediatelyRender: false,
    // The rules are in globals.css, because the page allows no styles that a script adds.
    injectCSS: false,
    editorProps: {
      attributes: {
        id,
        role: "textbox",
        "aria-multiline": "true",
        "aria-labelledby": `${id}-label`,
        ...(described && { "aria-describedby": described }),
        class: "rich-text min-h-40 px-3 py-2.5 outline-none",
      },
    },
    onUpdate: ({ editor }) => onChange(editor.isEmpty ? undefined : editor.getJSON()),
  });
  const state = useEditorState({
    editor,
    selector: ({ editor }) =>
      editor && {
        level: String(editor.getAttributes("heading").level ?? 0),
        ...Object.fromEntries(
          ["bold", "italic", "strike", "code", "link", "bulletList", "orderedList", "blockquote", "codeBlock"].map(
            (name) => [name, editor.isActive(name)],
          ),
        ),
        undo: editor.can().undo(),
        redo: editor.can().redo(),
      },
  });
  const run = (command, ...options) =>
    editor
      ?.chain()
      .focus()
      [command](...options)
      .run();

  function applyLink(event) {
    event.preventDefault();
    event.stopPropagation();
    const href = linking.href.trim();
    if (href && !LINK.test(href)) return setLinking({ ...linking, problem: problemText({ problem: "invalid_link" }) });
    const chain = editor.chain().focus().extendMarkRange("link");
    if (!href) chain.unsetLink().run();
    else if (editor.state.selection.empty && !editor.isActive("link")) {
      chain.insertContent({ type: "text", text: href, marks: [{ type: "link", attrs: { href } }] }).run();
    } else chain.setLink({ href }).run();
    setLinking(null);
  }

  return (
    <div className="flex flex-col gap-2">
      <span id={`${id}-label`} className="font-medium">
        {label}
      </span>
      {hint && (
        <p id={`${id}-hint`} className="text-sm text-muted">
          {hint}
        </p>
      )}
      <div className="rounded-md border border-transparent bg-subtle focus-within:border-control">
        <Toolbar.Root aria-label={`Format ${label}`} className="flex flex-wrap items-center gap-0.5 border-b p-1">
          <span className="relative">
            <Toolbar.Button asChild>
              <select
                aria-label="Style of the paragraph"
                value={state?.level ?? "0"}
                disabled={disabled}
                onChange={({ target }) =>
                  target.value === "0" ? run("setParagraph") : run("setHeading", { level: Number(target.value) })
                }
                className="h-9 appearance-none rounded-md bg-subtle pr-7 pl-2 font-medium text-muted hover:text-foreground max-md:h-11 max-md:text-lg"
              >
                {LEVELS.map(([level, name]) => (
                  <option key={level} value={level}>
                    {name}
                  </option>
                ))}
              </select>
            </Toolbar.Button>
            <CaretDownIcon
              size={14}
              aria-hidden="true"
              className="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-muted"
            />
          </span>
          <Tool label="Bold" icon={TextBIcon} active={state?.bold ?? false} onClick={() => run("toggleBold")} />
          <Tool
            label="Italic"
            icon={TextItalicIcon}
            active={state?.italic ?? false}
            onClick={() => run("toggleItalic")}
          />
          <Tool
            label="Strikethrough"
            icon={TextStrikethroughIcon}
            active={state?.strike ?? false}
            onClick={() => run("toggleStrike")}
          />
          <Tool label="Code" icon={CodeIcon} active={state?.code ?? false} onClick={() => run("toggleCode")} />
          <Tool
            label="Link"
            icon={LinkSimpleIcon}
            active={state?.link ?? false}
            aria-expanded={Boolean(linking)}
            onClick={() => setLinking(linking ? null : { href: editor.getAttributes("link").href ?? "" })}
          />
          <Tool
            label="List with dots"
            icon={ListBulletsIcon}
            active={state?.bulletList ?? false}
            onClick={() => run("toggleBulletList")}
          />
          <Tool
            label="List with numbers"
            icon={ListNumbersIcon}
            active={state?.orderedList ?? false}
            onClick={() => run("toggleOrderedList")}
          />
          <Tool
            label="Quote"
            icon={QuotesIcon}
            active={state?.blockquote ?? false}
            onClick={() => run("toggleBlockquote")}
          />
          <Tool
            label="Block of code"
            icon={CodeBlockIcon}
            active={state?.codeBlock ?? false}
            onClick={() => run("toggleCodeBlock")}
          />
          <Tool label="Line between parts" icon={MinusIcon} onClick={() => run("setHorizontalRule")} />
          <Tool
            label="Undo"
            icon={ArrowCounterClockwiseIcon}
            aria-disabled={!state?.undo}
            onClick={() => run("undo")}
          />
          <Tool label="Redo" icon={ArrowClockwiseIcon} aria-disabled={!state?.redo} onClick={() => run("redo")} />
        </Toolbar.Root>
        {linking && (
          <div
            className="flex flex-wrap items-end gap-3 border-b px-3 py-3"
            onKeyDown={(event) => {
              if (event.key === "Enter") applyLink(event);
              if (event.key !== "Escape") return;
              setLinking(null);
              editor.commands.focus();
            }}
          >
            <div className="min-w-0 flex-1 basis-60">
              <Field
                label="Link to"
                name={`${id}-link`}
                autoFocus
                value={linking.href}
                problem={linking.problem}
                placeholder="https://"
                inputMode="url"
                className="border-line bg-background"
                onChange={({ target }) => setLinking({ href: target.value })}
              />
            </div>
            <Button onClick={applyLink}>{linking.href.trim() ? "Set link" : "Remove link"}</Button>
          </div>
        )}
        <EditorContent editor={editor} />
        {!editor && <div className="min-h-40" />}
      </div>
      {problem && (
        <p id={`${id}-problem`} className="text-sm text-danger">
          {problem}
        </p>
      )}
    </div>
  );
}
