# Rushwork

Headless CMS. Next.js Studio at the root (JavaScript, `.jsx`), Rust modular monolith in `backend/`. How to run it: `README.md`.

## Rules

- `DESIGN.md` is the authority for every screen. No cards, modals, toasts, shadows, gradients or blur. Only `rounded-md`.
- Icons are Phosphor. shadcn components use the Radix base, and are restyled to `DESIGN.md` when they are added.
- The Rust server decides every permission. Next.js holds no password logic, no database access and no secrets.
- Ask for a permission in code, never for a role name. A person outside a project gets 404, not 403.
- SQL is fixed text inside its own module. Handlers contain none. `AssertSqlSafe` is refused by CI.
- Never log or store in an audit event: passwords, cookies, tokens, codes, keys, email addresses typed by strangers, or full paths with a query.
- Nothing outside the database is changed inside a transaction. No database connection is held while hashing a password.
- A deleted project closes at once, can be restored by an owner for 30 days, and is then erased by the worker.
- New package versions wait 7 days (`.npmrc`, `backend/.cargo/config.toml`). Install a package in the phase that first uses it.
- A page appears in the navigation only once it exists.
- No em dashes in text.

Order of authority: the user, `DESIGN.md`, antislop, then the other skills. The shadcn skill suggests cards, dialogs and toasts. Here it is overruled.

<!-- antislop:start -->

## antislop

For UI, copy, people, mobile layout, or code comments work, read `.agents/skills/antislop/SKILL.md` (core) and then the skill for the task:

- UI / visual: `.agents/skills/antislop-ui/SKILL.md`
- Copy & text: `.agents/skills/antislop-copywriting/SKILL.md`
- People: `.agents/skills/antislop-human/SKILL.md`
- Mobile / responsive: `.agents/skills/antislop-layoutmobile/SKILL.md`
- Code comments: `.agents/skills/antislop-code/SKILL.md`
  Before starting, follow the core's "Two Usage Modes" section in strict order: explicit session instruction first, then global preference, then ask.

<!-- antislop:end -->
