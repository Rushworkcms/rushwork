# Rushwork Design System & UI Architecture

**Document:** `DESIGN.md`
**Product type:** Open source, self-hosted, headless content management system
**Frontend:** Next.js, React, JavaScript (`.jsx`), Tailwind CSS
**UI primitives:** Radix UI
**Data tables:** TanStack Table, when a table needs more than sorting and filtering
**Icons:** Phosphor for interface actions. Logo and drawings are original
**Animations:** CSS on inline SVG for loaders and empty states
**Rich text:** Editor.js core. Its toolbars and block tools are drawn here, with the controls of this document
**Design philosophy:** Flat, cardless, content-first, line-framed SaaS interface.

**Design Read:** a signed-in content tool for editors and developers, in a flat, cardless, line-framed style.
**Dials:** ENERGY 1 (people write here for hours) / RHYTHM 2 (sign-in, empty, and list screens differ in shape) / MOTION 2 (movement only where it explains something).

---

# 1. Design Philosophy

## 1.1 Overall Design Direction

Rushwork must have a modern, professional, minimal, and content-first interface. The entire application should feel like one continuous workspace rather than a collection of separate cards, floating panels, decorative containers, and disconnected sections.

The visual language should follow a flat design philosophy with a shallow visual hierarchy, minimal component nesting, consistent spacing, carefully selected typography, solid background colors, and subtle separators.

The application must prioritize the actual work users perform: modeling content, writing entries, managing media, working with others, and completing reviews.

The interface must never compete with the code or information being presented.

Every visual element should have a functional purpose. Avoid decorative components that do not communicate useful information, improve navigation, or support an interaction.

## 1.2 Flat, Cardless, Content-First Design

The application must follow a flat, cardless page layout.

This is one of the most important design requirements.

A cardless interface does not mean removing all structural wrappers from the React component tree. It means avoiding unnecessary visual containers around individual components.

For example, a dashboard should not be constructed using:

- A card containing every statistic.
- Another card containing the recent entries.
- Another card containing scheduled entries.
- Another card containing activity.
- Additional cards around individual list items.
- Nested cards inside those cards.

Instead, use a continuous page surface where the sections are organized through headings, spacing, typography, alignment, and subtle horizontal separators.

The preferred visual hierarchy is:

`Application Shell → Page → Section → Component`

Avoid unnecessary visual nesting such as:

`Application Shell → Page Container → Card → Inner Card → Content Wrapper → Component`

Use semantic HTML and React components freely. The restriction applies to unnecessary visual decoration, not the internal implementation structure.

### Core visual principles

1. One continuous application background.
2. One primary page surface.
3. No unnecessary card backgrounds.
4. No floating content containers.
5. No excessive borders.
6. No unnecessary rounded rectangles.
7. No decorative shadows.
8. No gradient backgrounds.
9. No glassmorphism.
10. No glowing accents.
11. No decorative blur.
12. No excessive visual nesting.

The application should feel like a clean professional desktop workspace.

## 1.3 Visual Hierarchy

Visual hierarchy must be established through:

- Typography.
- Font weight.
- Font size.
- Spacing.
- Alignment.
- Background contrast.
- Subtle separators.
- Consistent positioning.
- Functional color indicators.

Do not use shadows, glowing outlines, large rounded cards, or decorative background effects to establish hierarchy.

A section title should be recognizable because of its typography and positioning, not because it sits inside a large decorative container.

An entry should be distinguishable through its title, metadata, status, and row spacing rather than an individual card.

A finding should be distinguishable through severity, description, file reference, and status rather than a colorful panel.

## 1.4 Design Principles

The entire application must follow these principles:

| Principle      | Description                                             |
| -------------- | ------------------------------------------------------- |
| Flatness       | Solid colors and no decorative depth                    |
| Simplicity     | Only necessary visual elements                          |
| Consistency    | Shared design rules across all pages                    |
| Clarity        | Important information is immediately recognizable       |
| Density        | Display useful information without excessive whitespace |
| Readability    | Typography and contrast remain comfortable              |
| Accessibility  | Keyboard navigation and visible focus states            |
| Functionality  | Every component must have a meaningful purpose          |
| Predictability | Interactions should behave consistently                 |
| Responsiveness | Layouts adapt to different screen sizes                 |

---

# 2. Absolute Visual Restrictions

These restrictions apply globally to every page, component, dropdown, sidebar, table, editor, and interaction.

## 2.1 No Gradients

Never use gradients anywhere in the application.

Do not use:

- Linear gradients.
- Radial gradients.
- Conic gradients.
- Gradient text.
- Gradient buttons.
- Gradient backgrounds.
- Gradient borders.
- Gradient overlays.
- Gradient illustrations.

All backgrounds must use solid colors.

## 2.2 No Glows

Never use glowing visual effects.

Do not use:

- Glowing buttons.
- Glowing borders.
- Neon outlines.
- Colored shadows.
- Glowing active navigation indicators.
- Glowing status indicators.
- Glowing icons.
- Glowing text.
- Ambient light effects.

Use normal color contrast and solid backgrounds to communicate active states.

## 2.3 No Glassmorphism

Do not use glassmorphism or translucent decorative surfaces.

Avoid:

- Frosted glass.
- Backdrop blur.
- Transparent floating panels.
- Glass navigation bars.
- Blurred backgrounds behind menus.
- Decorative transparency layers.
- Acrylic-style surfaces.

Menus must have solid, opaque backgrounds.

## 2.4 No Decorative Shadows

The interface must not depend on shadows for depth.

Avoid:

- Box shadows.
- Drop shadows.
- Sidebar shadows.
- Glowing shadows.
- Layered elevation effects.

Use solid background separation, spacing, and thin borders where necessary.

## 2.5 No Excessive Rounded Containers

Do not put every component inside a rounded rectangle.

Rounded corners should be reserved for controls that benefit from them, such as:

- Buttons.
- Inputs.
- Select controls.
- Dropdown menus.
- Small popovers.
- Avatars.
- Status badges.

The primary application layout should remain visually flat.

The radius is **6px everywhere it is used**: buttons, inputs, menus, popovers, avatars, focus rings. No other value exists in the Tailwind theme, and a lint rule rejects `rounded-*` classes other than `rounded-md`.

## 2.6 No Modals

Never use dialogs, alert dialogs, or overlay drawers. A confirmation expands inline, in the row or section it affects. A longer form is a page or an inline section.

---

# 3. Color System

The color system must use a carefully controlled collection of neutral colors.

Rushwork should support both dark and light themes.

The dark theme should be the primary design reference, while the light theme must receive equal attention and must not simply be an inverted version of dark mode.

Use solid background colors and neutral surfaces.

Every value is measured against `background`. Values live in `src/app/globals.css`, once per token.

## 3.1 Interface Tokens

| Token        | Dark                | Light               | Purpose                                                  |
| ------------ | ------------------- | ------------------- | -------------------------------------------------------- |
| `background` | `#0a0a0a`           | `#ffffff`           | Page, header                                             |
| `sidebar`    | `#0f0f0f`           | `#fafafa`           | Sidebar only, a very subtle distinction                  |
| `subtle`     | `#171717`           | `#f5f5f5`           | Hover, selected row, active navigation, menu surface     |
| `selected`   | `#333333`           | `#dcdcdc`           | The chosen option, hover on filled controls              |
| `foreground` | `#ededed` (16.9:1)  | `#171717` (17.9:1)  | Main text, main button fill                              |
| `muted`      | `#a1a1a1` (7.7:1)   | `#5c5c5c` (6.7:1)   | Descriptions, metadata                                   |
| `line`       | `#262626`           | `#e5e5e5`           | Guide lines and row separators, decorative               |
| `control`    | `#717171` (4.1:1)   | `#858585` (3.7:1)   | Border of a focused input, focus outlines, + marks. Not text |
| `chart-primary` | `#3987e5`        | `#2563eb`           | The data a chart is about. Only inside charts and share bars |
| `chart-compare` | same as `control` | same as `control`  | What it is compared with, and earlier days in a trend        |

Prefer `1px` separators. Do not surround every section with a border. Do not add another background for an individual section.

High contrast replaces these and the semantic colors with stronger values. See Settings in section 22.

## 3.2 Brand Tokens

| Token   | Dark              | Light             | Purpose                      |
| ------- | ----------------- | ----------------- | ---------------------------- |
| `brand` | `#ff8a3d` (8.4:1) | `#c2410c` (5.2:1) | Lines and marks in drawings  |

**Strand orange** is the one brand color. Rushwork is weaving with rushes, so only the strand being worked is colored. It appears in the weave beside signed-out pages, page and section loaders, and empty states. The logo itself stays in the text color. It is never a status and never a button, because it sits close to `warning` and `danger`.

Drawings use `control` for all other strands.

## 3.3 Semantic Colors

Semantic colors should communicate actual application states.

Do not use them as decorative accents.

| State       | Dark      | Light     | Usage                           |
| ----------- | --------- | --------- | ------------------------------- |
| `success`   | `#4ade80` | `#15803d` | Published, completed, successful |
| `warning`   | `#fbbf24` | `#a16207` | Pending, caution, attention     |
| `danger`    | `#f87171` | `#b91c1c` | Failed, critical, rejected      |
| `info`      | `#60a5fa` | `#1d4ed8` | In review, informational        |
| `muted`     | `#a1a1a1` | `#5c5c5c` | Unknown, inactive, unspecified  |

Each theme has its own values so status text passes 4.5:1 in both.

Use semantic colors carefully.

For example, a published entry can display a green status label, but the entire row should not become green.

A failed job can display a red label, but the entire section should not become a red card.

### Status presentation

Use compact labels with small amounts of background contrast when necessary.

Examples:

- Draft: neutral.
- In review: blue.
- Published: green.
- Changes requested: orange.
- Archived: neutral.
- Failed: red.

Semantic colors must be consistent across the entire application.

### Status icons

A state is a 16px Phosphor icon with text, never a plain dot. The shape names the state, so it reads without the color. Only the icon has the semantic color. The text stays `foreground`.

| State                                  | Icon          | Color     |
| -------------------------------------- | ------------- | --------- |
| Running, this device, done, published  | CheckCircle   | `success` |
| Not used, off                          | MinusCircle   | `muted`   |
| Draft                                  | CircleDashed  | `muted`   |
| Waiting, scheduled                     | Clock         | `muted`   |
| In review                              | Eye           | `info`    |
| Two-step codes needed                  | Key           | `warning` |
| Access removed                         | Lock          | `warning` |
| Works, but needs attention             | Warning       | `warning` |
| Failed, not running                    | XCircle       | `danger`  |

`Status` in `src/components/ui/status.jsx` draws them. While something loads, the Dot Matrix loader takes the icon's place.

## 3.4 Accent Color

The default accent should be neutral.

The primary button is inverted: `foreground` fill with `background` text. At most one per screen.

The product should not depend on a strong blue accent throughout the interface.

Semantic colors remain available for their intended status purposes.

The accent must not create neon, glow, or gradient effects.

## 3.5 Color Usage Rules

- Use the main background for the page.
- Use the sidebar background for navigation.
- Use `subtle` for meaningful interactive states.
- Use borders only when separation is necessary.
- Use primary text for important information.
- Use muted text for supporting information and metadata.
- Use semantic colors for status communication.
- Never use color as the only indicator of meaning.
- Always preserve sufficient text contrast.

---

# 4. Typography System

Typography is one of the main tools for creating hierarchy in this cardless interface.

Use a consistent sans-serif typeface.

Font: Geist for the interface. Geist Mono only for code, keys, and one-time codes, because those need aligned characters.

## 4.1 Font Scale

| Token         | Size | Weight | Usage                     |
| ------------- | ---- | ------ | ------------------------- |
| `--font-xs`   | 12px | 400    | Metadata                  |
| `--font-sm`   | 13px | 400    | Secondary content         |
| `--font-base` | 14px | 400    | Default interface         |
| `--font-md`   | 15px | 400    | Important body text       |
| `--font-lg`   | 16px | 500    | Section headings          |
| `--font-xl`   | 20px | 600    | Page headings             |
| `--font-2xl`  | 24px | 600    | Main page titles          |
| `--font-3xl`  | 28px | 600    | Occasional large headings |

The default application font size should be approximately 14px.

The application should be information-dense without becoming difficult to read.

## 4.2 Font Weights

Use the following weights:

- 400: Regular body text.
- 500: Medium labels and controls.
- 600: Important headings.

Do not make every heading bold.

Do not use excessively heavy typography.

## 4.3 Line Height

| Content          | Line height |
| ---------------- | ----------- |
| Interface labels | 1.4         |
| Body text        | 1.5         |
| Descriptions     | 1.5         |
| Page headings    | 1.2         |
| Code             | 1.5         |

## 4.4 Typography Hierarchy

Every page should have:

1. Page title.
2. Optional description.
3. Section heading.
4. Main content.
5. Secondary metadata.

Avoid unnecessarily large marketing-style headings inside the application dashboard.

The interface is a working environment, not a landing page.

---

# 5. Spacing System

Use a consistent spacing scale.

The application should feel organized through spacing rather than decorative containers.

| Token      | Size | Usage                 |
| ---------- | ---- | --------------------- |
| `space-1`  | 4px  | Small icon gaps       |
| `space-2`  | 8px  | Control spacing       |
| `space-3`  | 12px | Compact content       |
| `space-4`  | 16px | Standard spacing      |
| `space-5`  | 20px | Content grouping      |
| `space-6`  | 24px | Section spacing       |
| `space-8`  | 32px | Major separation      |
| `space-10` | 40px | Large section gaps    |
| `space-12` | 48px | Page-level separation |

Avoid arbitrary spacing values whenever an existing token works.

## 5.1 Content Density

The application should prioritize information density.

Tables and lists should display useful information without excessive row heights.

However, information density should not mean compressing everything.

Use comfortable spacing around headings, sections, and primary actions.

---

# 6. Application Shell

The application shell consists of:

- Root application background.
- Attached sidebar.
- Workspace header.
- Main content region.
- Optional contextual workspace panels.

The shell must remain consistent throughout the authenticated application.

## 6.1 Overall Layout

Use a full-height application layout: `min-height: 100dvh`, with the sidebar attached to the left edge, the header at the top of the main area, and content filling the rest.

Do not use `100vh`. Phone browser bars cover part of it.

Do not use a centered floating dashboard container, and do not surround the workspace with a large rounded rectangle.

```
Application
├── Sidebar
└── Workspace
    ├── Header
    └── Main Content
        ├── Page Header
        └── Page Sections
```

## 6.2 Sidebar

Fixed to the left side of the shell. Expanded width 248px, collapsed width 64px. The choice is remembered in the browser.

### Top section

- Rushwork logo and product name.

### Navigation

Only pages that exist are listed. In a project: Overview, then the groups Content, Delivery, People and Project. Releases stand below Environments, and API below them. One entry can hold several pages as tabs, and stays marked on all of them. The last one holds Settings, Usage and Activity. In a person's own settings: Profile, Security, Devices, and Activity. No disabled or empty entries before that.

### Bottom section

- Current user avatar, display name, and account menu.

**Account menu.** 224px wide. In this order: Your account, Documentation, the theme, the layout, and Sign out.

- The theme is one row: the word "Theme" on the left, and three icon buttons on the right for System, Dark, and Light. The chosen one has a `selected` fill. It applies at once and the menu stays open.
- The layout is the same kind of row, with an icon for Centered and one for Wide. Phones do not have it, because there it changes nothing.
- Each icon has an accessible name and shows it on hover.
- Up and down treat the theme as one stop. Left and right move between its icons.

Icons are Phosphor, 18px.

### Active navigation state

- `subtle` background.
- `foreground` text.
- `aria-current="page"`.

Do not use glowing indicators, gradients, or shadows.

### Hover state

`subtle` background, 120ms.

### Collapsed sidebar

- Hide text labels, keep icons, and show tooltips.
- Preserve active states.
- Keep the logo and the account menu.

### A menu that stands still

The sidebar never scrolls.

- It is shown from 768px wide and 684px high. A smaller window gets the menu button of the phones.
- Rows share the height. They are 40px high where there is room, and less on a low screen, but never under 26px.
- The last row ends above the account menu, so nothing is hidden behind it.

### Phones

Below 768px the sidebar is replaced by a menu button in the header. It opens the navigation inline, pushing the page down. It is not an overlay.

### Documentation

The documentation has more pages than a flat list can hold, so its navigation is a tree. It is 288px wide.

- Sections and groups are buttons with a caret that open and close in place. Pages are links.
- Each level hangs on its own 1px `border` line and is 19px further in than the one above.
- The open page has `foreground` text, medium weight, `aria-current="page"`, and a 2px `foreground` mark on the line. It has no fill, because the mark already shows the place.
- The branches that lead to the open page are open. Going to another page closes nothing.
- "On this page" uses the same line and the same mark for the part that is being read.
- Above the title, the page repeats its way through the tree.
- A row is 32px high, and 44px on touch screens and in the menu of a phone.

## 6.3 Workspace Header

Compact and functional, 56px high. It contains:

- Sidebar toggle.
- Project picker, right beside the navigation.
- Current page name, after a slash.
- Account menu on phones, where the sidebar is hidden.

**Project picker.** Shows which project the person is in, and switches between their projects. It takes the place of the project's name in the path, so the name is never written twice.

- The button is 32px high and only as wide as the name, up to 192px. It has a 20px avatar, the name, and an up and down arrow. It is 44px high on touch screens.
- It opens a panel of 256px under the button: a search field, the projects by name, a line, and "All projects". The current one has a check. Archived and suspended ones say so.
- The search field has the focus. The arrow keys move into the list. The first 50 projects are there at once, and the server is asked only when there are more.
- It is the same on phones and beside a collapsed sidebar. It never moves into the navigation.

**Environment.** Which environment the lists show. It stands between the project and the page name, on the pages of Websites, API and Webhooks, and on the list of Content. Everywhere else it would mean nothing, so it is not there.

- A menu under a button with the icon and the full name. Production is always written out, and never only a color.
- The first line of the menu says what the choice does on this page. The options follow, with a check at the chosen one, then a line and "All environments".
- The choice belongs to one project and one browser. After something is added or moved, it follows to the environment of that thing.
- The line below a list says "Production only." and links to what the others have, so nothing seems to be missing. The environment has no column of its own there.

Search and filters stand in one row under the page header of the list they belong to. They are part of the address, so a filtered list can be sent to somebody. Notifications are added when the product sends them.

A thin line runs under the header. No blur or transparency.

## 6.4 Main Content

The main content should use the available viewport width.

Recommended desktop padding:

- Horizontal: 28px to 32px.
- Vertical: 24px to 28px.

Use consistent content alignment across pages.

Each person chooses one of two layouts. A cookie keeps the choice, so the page arrives in the right width.

| Layout         | What it does                                                                                            |
| -------------- | ------------------------------------------------------------------------------------------------------- |
| Wide (default) | Content uses the full width. From 1400px on, a website, a key or a member opens beside its list, 560px wide |
| Centered       | Content is at most 1152px wide and stands in the middle. Lines still run to the edges                    |

- Both have the same address and the same components. Below 1400px the details are always a page of their own.
- The row of the open details has a `subtle` fill, and its button says Close. The name of the page stays the `h1`, and the name of the details is an `h2`.
- The entry editor, the preview and the versions always use the full width.
- Media is a workspace with columns of its own. Centered, it is at most 1440px wide, because three columns do not fit in 1152px. See section 22.
- The space at the sides comes from `px-edge`, `pl-edge` and `pr-edge` only. Never write a padding for the edge of a page by hand.
- What stands inside the page asks for its own width with container queries (`@3xl:`), because beside a list it has less room than the window.

Do not force every page into the same narrow maximum width.

Content lists, media, and the entry editor should use the available horizontal space.

Use a narrower reading width only for content that benefits from it.

---

# 6A. Sightlines

The identity of Rushwork. 1px lines run edge to edge and cross at the edges of the layout, with a small + on each crossing. A frame is simply where lines meet. Nothing is filled.

| Where                            | Lines                                                                                          |
| -------------------------------- | ---------------------------------------------------------------------------------------------- |
| Signed-out pages                 | Split screen: logo, one sentence and the weave at the left, the form at the right, one line between. On phones the left side becomes a header with a strip of weave |
| Sign-in, centered (a setting)    | 448px column. Two vertical lines, top to bottom. Two horizontal lines, edge to edge. 4 + marks |
| Signed-in shell                  | One vertical line on the sidebar edge, full height. One horizontal line under the header. + where they cross |
| Page sections                    | One line from the sidebar edge to the window edge, with a + on the sidebar edge                |
| Loading, empty, error, not found | The sign-in frame, centered in the main area                                                   |
| Tables                           | Every row line runs from the sidebar edge to the window edge. A + only at the last line        |
| Lists inside a section           | Row lines inside the content only. No +                                                        |
| Menus, tooltips                  | No guide lines. 1px `line` border                                                              |
| Phones                           | Vertical lines sit in the 16px gutters. Horizontal lines stay full width                       |

Limits:

- One frame per screen, never nested.
- A + only where two guide lines really cross.
- Lines are 1px borders and the + is two 1px bars, in solid tokens, hidden from assistive technology.

Built with `GridFrame`, `Section`, and `Cross` in `src/components/layout`.

---

# 7. Page Layout Architecture

Every page should follow a predictable structure.

## 7.1 Page Header

A page header should contain:

- Page title.
- Optional description.
- Primary action.
- Optional secondary actions.

Example:

```
Content

Everything written in this project.

[Filters] [New entry]
```

The title should be visually dominant.

The description should use secondary text.

Actions should remain compact.

Do not put the entire page header inside a card.

## 7.2 Section Structure

Use section headings and separators.

Example:

```
Overview

[Page description]

─────────────────────────────────────

Project statistics

[Horizontal statistics]

─────────────────────────────────────

Recent entries

[Entry table]

─────────────────────────────────────

Recent activity

[Activity list]
```

This structure is preferred over wrapping every section in a card.

## 7.3 Horizontal Statistics

Statistics should be displayed as a horizontal strip.

Example:

```
Entries            Drafts         In review             Scheduled
12                 8              4                     6
```

Use:

- Large but restrained numbers.
- Small descriptive labels.
- Vertical separators where useful.
- Consistent widths.
- Tabular numerals.

Do not create a four-card statistics grid.

The strip has, for each number:

- its status icon and label
- one bar per day beside it. Earlier days are `chart-compare`, today has the color of the status. The bars are decoration for screen readers, because the text below says the change
- the change in 7 days and the share of all of them

Lines separate the numbers. Below 768px they form two columns. Choosing one filters the table below it. A number that isn't complete has a **+**, and then no change is shown.

## 7.4 Empty States

One idea runs through all of them: the weave with one strand missing. The empty place is dashed, and the orange strand shows where the next one goes.

| Situation                 | Drawing                                  | Action                |
| ------------------------- | ---------------------------------------- | --------------------- |
| No project yet            | One strand, the other three dashed       | Create a project      |
| No entries yet            | Three strands, the fourth dashed         | Write the first entry |
| Only you are a member     | Two strands, two dashed                  | Invite someone        |
| Page not found            | The logo                                 | Go to the start page  |
| Loading failed            | The logo                                 | Try again             |

- Title, one sentence with the cause, at most one action. Left-aligned, inside the line frame, never in a card.
- The drawing shows the real situation. It is hidden from screen readers because the text says the same.
- A search or filter with no matches is one line of text with a "Clear filters" action, no drawing.
- New pages build their drawing from the same strands.

---

# 8. Weave

The product's own drawing, used in the logo, beside signed-out pages, in loaders and in empty states.

- Flat strands pass over and under each other, in `control`. No shading.
- One strand may be `brand`: the one being worked. In a flow it ends further to the right with every step, and runs all the way through at the end.
- It never sits behind text.

# 9. Content Screens

Each is drawn before it is built. Lists are tables, blocks are rows divided by lines, and depth never adds boxes in boxes. Media has thumbnails as well, see section 22.

## 9.1 Content types

The approved canvas "Rushwork content types screens" is the reference.

- One type has four address tabs: Fields, Versions, API, Settings. The tabs of a chosen field are General, Rules, Appearance, API.
- **The builder** has a layout of its own, by the room it gets and not by the window:

| Room         | Wide layout                                      | Centered layout                          |
| ------------ | ------------------------------------------------ | ---------------------------------------- |
| 1120px, more | Kinds 240px, fields, settings of the field 360px | One column, settings below the chosen row |
| 760 to 1119px | Fields and settings 360px. "Add a field" opens the kinds in the page | The same |
| Less         | One column, settings below the chosen row        | The same                                 |

- Nothing is sent while somebody types. "Save draft" sends the whole draft, "Review changes" is the primary button, and "Publish version 4" is the only one in the review.
- The review says in full sentences what changes, what it does to entries, and who reads it. A tick is asked only for what cannot be put right by publishing again.
- A field is moved by its handle or by "Move up" and "Move down". Each move is said in a sentence: "Text moved to place 3 of 6."
- After adding a field the focus is in its name. After removing one it is on the next field.
- Private means private for websites, and the setting says so.

## 9.2 Writing in blocks

- Rich text is one column of blocks inside the page. It has no frame and no fixed toolbar.
- The handle and the plus stand in the left margin of the block that is in use. On phones they stand above it.
- Tools for chosen words stand in the line above their block. Nothing floats over the text.
- "/" opens the list of blocks in the page, and a button does the same. Every tool works with the keyboard.
- Somebody who cannot change an entry gets the drawn text, without the editor.
- On phones the bar with "Save draft" is part of the page. From 768px it stays at the top.

# 10. Preview

Added with the preview phase. The site fills the main area.

---

# 11. Forms and Inputs

All form elements should use consistent dimensions and styling.

## 11.1 Inputs

Input height: 44px.

Use:

- A solid `subtle` fill and no visible border.
- Clear labels.
- Consistent horizontal padding.

On focus, the input's own 1px border turns `control`. Nothing is drawn outside the input: no outline, ring, or glow.

A refusal that belongs to no field stands above the form. On a long form, the page scrolls to it.

## 11.2 Buttons

Provide three button styles:

### Primary

Used for important actions.

- Solid neutral background.
- High-contrast text.
- Medium font weight.
- Compact padding.

### Secondary

Used for supporting actions.

- Solid `subtle` fill, `selected` on hover.
- No visible border. Filter menus look the same.
- Normal text color.

### Destructive

Used for destructive actions.

- Red text on the same `subtle` fill, no red border.
- Clear confirmation where necessary.

Buttons must not use gradients or shadows.

### No bright borders

Never use a `foreground` border or outline to show that something is chosen or focused. In dark mode it becomes a white frame that pulls the eye away from the content.

| State                      | How it shows                                                              |
| -------------------------- | ------------------------------------------------------------------------- |
| Chosen                     | `selected` fill, heavier `foreground` text, and a check where there is room |
| Hover                      | The next fill: `subtle`, then `selected`                                  |
| Keyboard focus, buttons    | 2px `control` outline, 2px away. Does not show after a mouse click        |
| Focus, inputs              | The input's own border turns `control`                                    |

High contrast is the exception. People choose it to see edges, so controls get a `control` border there.

## 11.3 Button Dimensions

| Type                                | Height |
| ----------------------------------- | ------ |
| Default                             | 44px   |
| Compact, inside rows and the header | 36px   |

Compact controls still get a 44px touch area on touch screens. Radius is always 6px.

## 11.4 Loading Button

The button keeps its width and height. Its icon becomes the Dot Matrix loader, the label says what is happening ("Signing in..."), further clicks are ignored, and focus stays.

---

# 12. Radix UI Component Guidelines

Use Radix UI as the accessible interaction foundation.

The visual styling must remain consistent with the flat design system.

Recommended primitives:

| Radix primitive | Application usage            |
| --------------- | ---------------------------- |
| DropdownMenu    | Actions and account menus    |
| ContextMenu     | Entry and media actions      |
| Select          | Filters and configuration    |
| Popover         | Compact contextual controls  |
| Tooltip         | Icon explanations            |
| Tabs            | Places inside one entry      |
| ScrollArea      | File explorer                |
| Separator       | Section separation           |
| Checkbox        | Selection and settings       |
| Switch          | Preference controls          |
| RadioGroup      | One choice from a few        |
| Collapsible     | File tree                    |
| Accordion       | Expandable details           |

Menus should have solid backgrounds and clear boundaries.

Dialog and AlertDialog are not used (see 2.6).

Focus states must be visible and accessible.

---

# 13. Tables and Lists

Tables are fundamental to Rushwork.

Use TanStack Table where advanced table functionality is required.

## 13.1 Table Appearance

Tables should use:

- Solid page background.
- Subtle horizontal row separators.
- Compact but readable rows.
- Consistent column spacing.
- Clear headers.
- Subtle hover backgrounds.
- Proper alignment.

Avoid:

- Card-based table rows.
- Heavy borders around every cell.
- Excessively large row heights.
- Decorative backgrounds.
- Unnecessary rounded table containers.

## 13.2 Row Interactions

Rows may support:

- Navigation.
- Selection.
- Context actions.
- Keyboard focus.
- Hover highlighting.

## 13.3 The Table

There is one table, `DataTable` in `src/components/ui/data-table.jsx`, built on TanStack Table.

| Part         | Rule                                                                                                     |
| ------------ | -------------------------------------------------------------------------------------------------------- |
| Lines        | 1px `line`, on the cells, across the full width of the page. Never a box around the table                |
| Gutter       | 32px inside the first and last cell, 16px on phones, so text lines up with the page title. `table-gutter` |
| Rows         | 40px, 32px in Compact (`--row-height`). Rows with two lines: 48px and 40px (`--tall-row-height`)         |
| Header       | 36px, 13px `muted`. Stays at the top while the page scrolls                                              |
| Columns      | The name takes the space that is left and is cut last. The owner is cut before the name                  |
| Order        | A header that sorts is a button with an arrow and sets `aria-sort`. Text starts with A, numbers and times with the highest |
| Numbers      | Right-aligned, tabular                                                                                   |
| Room         | A column has a width from which it is shown. "Centered" pages stay narrow, so they use `roomy` and not the window |
| Hover        | `subtle`                                                                                                 |
| Selected     | `subtle` and a filled box. With hover, `selected`                                                        |
| Narrow       | Below 768px of space the other cells wrap under the name, and a row is at least 60px                     |
| Touch        | Boxes and row buttons are 44px                                                                           |
| Loading      | Still bars in the real columns                                                                           |
| Paging       | 50 rows. Previous and Next show only when there is more than one page                                    |

Selection:

- The header box selects the rows of this page only and has three states.
- A selection survives searching, filtering, and paging. A row that can't be chosen has no box.
- A bar at the bottom of the window shows the count, Clear, and the primary action. The filters stay usable.
- After the action, focus moves to its result.

Interactive rows must provide a visible indication of their state.

## 13.3 Lists

Lists should use natural document flow.

Separate items through spacing or subtle dividers.

Do not automatically wrap each item in a card.

---

# 13A. Charts and People

A chart answers a question that a number can't. Prefer the number, and put it above the chart.

| Part          | Rule                                                                                                   |
| ------------- | ------------------------------------------------------------------------------------------------------ |
| Form          | Columns from zero, square ends, 2px apart. One axis                                                    |
| Color         | `chart-primary` for the subject, `chart-compare` for the comparison. Status colors stay with statuses  |
| Text          | Text tokens, never a series color. A legend from two series on                                        |
| Grid          | Few solid 1px `line` lines, horizontal                                                                 |
| Reading       | The whole column band shows the values. With the keyboard: Tab, arrow keys, Escape                     |
| Table         | Every chart has "Show as table" with the same numbers                                                  |
| Missing data  | A gap or one sentence. Never a zero                                                                    |
| Motion        | None                                                                                                   |

Built with `BarChart` and `ChartPanel` in `src/components/ui`. Check a new color with a color-blindness tool on both backgrounds.

People are always shown with their picture, in `Avatar`: 6px corners, the first letter when there is no picture, and a deleted account as "?". The login stands beside it, or is the accessible name where only pictures fit. Bots are labelled "bot".

---

# 14. Confirmations, Dropdowns and Popovers

## 14.1 Inline Confirmation

A destructive action asks in place. The row expands to show what will happen, a confirming button that names the action, and Cancel. Focus moves to Cancel, and returns to the original button when it closes. Escape cancels. The second click of a double click answers nothing. A problem disappears as soon as its answer is changed. A question that takes nothing away and asks for a text starts in that field, and Enter there says yes.

## 14.2 Dropdown Menus

Menus should have:

- Solid background.
- Clear item spacing.
- Consistent icon alignment.
- Subtle hover state.
- Keyboard navigation.

## 14.3 Popovers

Use popovers for small contextual controls.

Do not use popovers to display entire application pages.

---

# 15. Theme System

The application must support:

- Light.
- Dark.
- System.

Dark is used until the person picks. System follows the computer and changes live. The choice is stored in the browser and applied by a small script in `<head>` before the first paint, so there is no flash.

Use CSS variables for design tokens.

All tokens live in `src/app/globals.css`, selected by `data-theme` on `<html>`.

Use one shared token system and change the token values according to the active theme.

Avoid maintaining separate component implementations for dark and light themes.

Every component must use the same semantic variables.

The theme must cover:

- Application shell.
- Sidebar.
- Header.
- Navigation.
- Tables.
- Forms.
- Dropdowns.
- Code viewer.
- Comments.
- Findings.
- Notifications.
- Empty states.

Code syntax themes may change according to the active theme, but the surrounding workspace must preserve the application's neutral visual language.

---

# 16. Animation and Transitions

Animations should be subtle and purposeful.

Animate only where it improves feedback or helps people understand a transition.

Recommended transition duration:

| Interaction         | Duration  |
| ------------------- | --------- |
| Hover               | 100–140ms |
| Button feedback     | 100–140ms |
| Sidebar collapse    | 180–220ms |
| Dropdown appearance | 120–160ms |
| Tab indicator       | 150–180ms |

Use simple opacity and position changes.

| Loader or drawing | Behavior                                                                  |
| ----------------- | ------------------------------------------------------------------------- |
| Page loader       | The orange strand passes through the logo's weave, 2.4s                   |
| Section loader    | The same, smaller, beside its text                                        |
| Button loader     | Dot Matrix: 3 x 3 dots, a diagonal wave every 1.2s, in the button's color  |
| Empty state       | Plays once, 1.3s: the missing strand slides into place                     |

These are CSS on inline SVG, because loading screens arrive before JavaScript. Page and section loaders appear after 300ms, so quick loads never flash them. Button loaders appear at once, because they confirm the click. Every loader has text beside it.

Avoid:

- Large scale animations.
- Bouncing.
- Elastic movement.
- Excessive spring effects.
- Continuous decorative animation. Only loaders repeat, because they report ongoing work.
- Animated gradients.
- Glowing transitions.
- Unnecessary loading animations.

With reduced motion, from the computer or from Settings, drawings show their finished shape with no movement.

Animation must never interfere with writing or reading.

---

# 17. Iconography

Use Phosphor consistently, in its regular weight.

Recommended icon sizes:

| Size | Usage                    |
| ---- | ------------------------ |
| 14px | Compact inline actions   |
| 16px | Standard interface icons |
| 18px | Navigation               |
| 20px | Important actions        |

Use consistent stroke widths.

Avoid mixing different icon libraries.

Icons should communicate functionality.

Do not add decorative icons to every heading.

---

# 17A. Logo

Four strands woven over and under, turned 45 degrees. One color, `currentColor`, no background shape.

| Version | File                             | Use                                                  |
| ------- | -------------------------------- | ---------------------------------------------------- |
| Mark    | `src/components/brand/logo.jsx`  | Signed-out pages and messages 52px, sidebar 28px     |
| Favicon | `src/app/icon.svg`               | Browser tab, follows the computer's theme            |

Do not add colors, outlines, rotation, or a filled shape behind it.

---

# 18. Responsive Design

Although Rushwork is primarily a desktop tool, the application must adapt to smaller screens.

## Desktop: 1200px and above

- Full sidebar.
- Full workspace header.
- Multi-column layouts.
- Entry editor with its details at the right.
- Full content tables.

## Tablet: 768px to 1199px

- Collapsible sidebar.
- Reduced horizontal spacing.
- Simplified tables.
- Contextual panels may collapse.
- The entry editor may use tabs for its details.

## Mobile: Below 768px

- Compact navigation.
- Navigation opens inline under the header.
- Tables use responsive columns or list representations.
- The entry editor becomes a single column.
- Its details become a separate view.

Do not squeeze several desktop columns into a phone.

Preserve the important functionality while changing the layout.

---

# 19. Accessibility

Accessibility is mandatory.

Follow these principles:

- Use semantic HTML.
- Support keyboard navigation.
- Provide visible focus indicators.
- Use accessible Radix primitives.
- Associate inputs with labels.
- Provide accessible names for icon-only buttons.
- Use appropriate ARIA attributes.
- Maintain sufficient text contrast.
- Do not communicate state through color alone.
- Support reduced motion.
- Preserve logical tab order.

Every interactive element must be usable without a mouse.

---

# 20. CSS Architecture

Use CSS variables for design tokens.

Keep styling centralized and predictable.

See `src/app/globals.css` for the values. Section 3 lists them.

Use semantic variables in components rather than hardcoding colors.

Avoid introducing random colors that are not defined in the design system.

---

# 21. Component Architecture

Organize UI components by responsibility.

```
src/components/
  brand/          logo, weave
  layout/         page (PageHeader, Section), cross, message
  ui/             button, dot-loader, status, and each shared control
  studio/         app-shell, theme-switch, and other parts of the signed-in shell
  auth/           signed-out layouts and form fields
  collaboration/  members, invitations, roles
```

A folder is added when its first page is built.

Shared components must use the same design tokens.

Do not create slightly different versions of the same button, input, status indicator, or navigation item for individual pages.

---

# 22. Page-Specific Design Rules

## Settings

Use a simple settings layout.

A settings sidebar may organize categories.

The main content should use headings, descriptions, forms, and separators.

Avoid a card for every setting.

Order: Appearance first, then Profile, Security, Devices, and Activity.

**Theme cards.** The one place with cards, because each card is a picture of the choice.

- Three small cards in one row, at most 576px together: System, Dark, Light. Below 296px they become rows with the picture on the left.
- Each shows the workspace drawn small in that theme, from the real color tokens. System shows light on the left half and dark on the right.
- The name sits under the picture. All cards have the same `line` border. The chosen one has a `selected` footer, heavier text, and a check, so color is never the only signal.

**Setting rows.** Name and one sentence on the left, control on the right. The control moves under the text when space is short. Rows are separated by lines and grouped under Color, Text, Layout, and Behavior.

- Two to four options use `SegmentedControl`. All options stay visible on one `subtle` fill, and the chosen one has a `selected` fill and heavier text. Nothing moves when the choice changes.
- Theme cards and segments are radio buttons: arrow keys move between them, and the choice applies at once. There is no Save button.
- "Reset appearance" shows only when something differs from the defaults. It acts at once and offers Undo.

**Appearance choices.** Each one is an attribute on `<html>`, listed in `src/lib/preferences-script.ts`. CSS reads the attribute, so components do not ask for it. The first value is the default.

| Choice          | Options                         | What changes                                                      |
| --------------- | ------------------------------- | ----------------------------------------------------------------- |
| Theme           | Dark, Light, System             | `color-scheme`                                                    |
| Contrast        | System, Standard, High          | Interface tokens. Text reaches at least 7:1                       |
| Text size       | Default, Small, Large, Larger   | Root size: 100%, 93.75%, 112.5%, 125%. Use rem for sizes          |
| Font            | Geist, System, Legible          | `--font-sans`. Legible is Atkinson Hyperlegible Next              |
| Link underlines | On hover, Always                | `quiet-link`                                                      |
| Density         | Comfortable, Compact            | `--row-height`, `--row-space`, `--section-space`, `--header-space` |
| Layout          | Wide, Centered                  | `px-edge`. In the account menu, see 6.4                           |
| Sidebar         | Expanded, Collapsed             | `--sidebar-width`                                                 |
| Guide marks     | Shown, Hidden                   | The + on crossings                                                |
| Motion          | System, Reduced, Full           | Everything that moves. New animations need the `motion-off` variant |
| Cursor          | Arrow, Hand                     | Buttons, options, and menu items                                  |
| Dates           | Relative, Exact                 | `Timestamp`                                                       |

**Search.** At the top right of the page header, 320px wide, full width on phones. `/` focuses it and Escape clears it.

- Sections that don't match are hidden. Matching words are marked, and settings found inside a section are listed under its description. In Appearance, only the matching rows stay.
- No match shows one line that repeats the search, with "Clear search".
- A link to a section clears the search first.

## Settings of a project

Three parts on one page, as tabs with an address each: General, Website, Content.

- General saves each value with its own button, because a name and a description have nothing to do with each other. Website and Content save the whole part at once.
- The page says where a value goes and from when it counts, beside the button that saves it.
- If somebody else saved the same part meanwhile, the server refuses, and the page says so. Nothing is overwritten unseen.
- In an archived project everything can be read, and there is no button to save.

## Steps

Only for something that is created whole and needs several answers, such as a project. At most three.

- All steps are one form. Going back loses nothing, and nothing is created before the last step.
- A finished step shrinks to one line with its answer and a button "Change".
- A problem that the server finds opens the step it belongs to.

## Overview of a project

In this order: facts, the warning that no website can read production, Needs attention, Next steps, Recent activity, Set up. Each part is there only when it has something to say and the role may see it.

## One environment

In this order: Content, Content types, Who reads it, Who may change it, Archive. While nothing can be published there because no type is released, that comes first, with the one step that solves it. Numbers stand in the name of a row, and the sentence below says the one thing that needs attention first: a lost DNS record, then one that is still missing, then the main website. Links from here also set the environment of the lists they lead to.

A permission for production stands right below the one it belongs to. Ticking it ticks that one too.

## API

Three parts with an address each, as tabs: Settings, Keys, Explorer. A person sees only the parts that their role may open.

- **Settings** changes nothing itself. Each group says how things are for the chosen environment and leads to the page that changes it.
- **Limits of a key** stand between what never changes and what ends the key. A problem in a list of lines names the line and repeats it: "Line 2 is no address: 203.0.113.300."
- In the wide layout, the list of keys drops the column with the requests while the details stand beside it.

**Explorer.** The addresses at the left in 296px, the open one at the right. Where there is less room, a select takes the place of the list.

- In this order: what the address does, Parameters, Answer, The same from your own program, Possible answers. The command shows only after an answer that worked.
- Nobody types a key here, and no key is ever shown.
- The answer says its number and its meaning in words. A wrong parameter is named at its field and once more in the answer.
- Code keeps its lines and scrolls inside its own area. The page never becomes wider or endless.
- Addresses that change something are not run from here. One link leads to the documentation.

## Usage and limits

**Usage** is one table: what, how much is used, the limit, and a bar for the share. Everybody in the project may see it, and nobody can change anything there.

- A number that is saved only now and then says "About".
- The bar is 6px high: a `subtle` track with a `control` bar, `warning` once nothing new fits. It has the numbers as its label. Without a limit there is no bar.
- With less room, the limit moves below the number and the bar goes away.
- When a project is full, a note above the title names both numbers and says first that everything keeps working, then the two ways out. The same sentence answers a form that adds one thing more.

**Limits of a project** is a page for the server owner, opened from the list of projects. Each field says what is used and what the server allows. An empty field uses the value of the server. After saving, the list says what the project may do now, in a sentence.

## Media

The drawn screens "Media Studio screens" are the reference. Folders, files and one open file stand side by side.

| Part    | Wide                 | Centered (at most 1440px) | Below 1400px               | Below 1024px           |
| ------- | -------------------- | ------------------------- | -------------------------- | ---------------------- |
| Folders | 240px                | 220px                     | The same                   | A view of the page     |
| Files   | The space that stays | The space that stays      | The space that stays       | Two pictures in a row  |
| Details | 340px                | 300px                     | A page of its own          | A page of its own      |

- Lines divide the three. Each scrolls by itself, and the header of the page stays.
- **Folders** are a tree with 32px rows, 44px on touch screens. A 1px line joins the levels. The kinds of files stand first, then the folders, then the trash. The chosen one has a `subtle` fill, like the page in the sidebar. A folder that would take the dragged files has a `selected` fill.
- **Thumbnails** have no frame around picture and words. A picture stands in a 4:3 field in `subtle`, never cropped. Below it are the name, one line of facts, and Public or Private with an icon and the word.
- **A chosen file** has a `selected` fill and a filled box. The open file has a `subtle` fill. Never an outline, which belongs to the keyboard focus.
- **A bar at the bottom** of the files shows the count, Clear and the actions. The search and the filters stay usable.
- **The list** is the table of section 13.3 with the same files, the same order and the same choice.
- **An upload** is a row above the files with its progress in words and a thin line. It can be cancelled, and a failed one can be tried again. Earlier failures stay until somebody removes them.
- **Dragging** moves files into a folder. The same is always possible by click, with "Move".
- A new folder, a move and deleting for good are asked where they happen, never in a window.
- What stops a file says what to do: "Office files with macros are not accepted. Save it as .xlsx and upload that."
- An address that opened once can be copied elsewhere. Making a file private says so.
- A message stays with the page it is about, and goes when another file, folder or question opens. "Saved." stands beside its button.
- Nothing moves under the pointer. A button that has nothing left to do stays in its place, and one that changes its word keeps its width.

## Releases

A list, a page for a new one, and a page for each one.

- **A new one** has two states at one address: choosing, then the summary or the problems. Going back to the choice loses nothing.
- The difference is a word, New or Changed, and a sentence that names it. Never a color alone.
- **The summary** says each version and each field in a full sentence, and what stays where it is. The button names the target: "Release to production".
- **Problems** come in one list, all at once. Each row says what is wrong and holds the one action that solves it: Add, Leave out, or Open entry.
- If something changed after the summary, a new summary takes its place and says so. The old button never starts it.
- **While it runs** a thin line shows the progress in `foreground`, with the count in words beside it. The page follows by itself, and says that it can be left.
- **After a failure** the first sentence says that nothing was changed. Then the reasons, and one button that starts again with the same choice.

## Accounts, projects and people

The approved canvas "Rushwork auth screens" is the reference. Its rules:

- Every signed-out page uses the split screen from section 6A.
- A row with more than one action has a menu of three dots, with pages first and questions after a line. A row with one action has a button.
- Lists are tables. Changing a role, removing a person, and cancelling an invitation are asked in the row itself.
- Deleting a project asks for its name. The project closes at once, and an owner can restore it for 30 days. "Deleted projects" shows them to owners only.
- An action that is not possible says why in place of its button.
- Results appear in the page, under the header. After an action the focus moves to that message, because the control that was used is gone.

---

# 23. Loading, Error and Empty States

Every data-driven page must support:

- Loading.
- Empty.
- Error.
- Success.
- Partial data.
- Permission denied.

A page that is loading keeps its shape: the title and the columns are already there, and still `subtle` bars stand where the values will be. One sentence says what is loading. The bars appear after 300ms, so a quick page never shows them. `Loading` in `src/components/layout/loading.jsx` knows the columns of every list, so change them there too.

The bars do not move.

Errors should provide a clear explanation and an actionable recovery option.

Empty states should tell users what is missing and what they can do next.

---

# 24. Performance and Implementation Rules

The visual system must not compromise performance.

Use:

- Next.js Server Components by default.
- Client Components only where interactivity is needed.
- Lazy loading for large code editors.
- Virtualization for very large file lists.
- Efficient table rendering.
- Optimized data fetching.
- Appropriate caching.
- Stable component boundaries.

Do not turn the entire dashboard into one large Client Component.

The entry editor may use client-side rendering because it requires rich interactions.

---

# 25. Global Design Rules for AI Coding Agents

These instructions are mandatory when generating or modifying application UI.

1. Always follow this design document.
2. Never introduce gradients.
3. Never introduce glows.
4. Never introduce glassmorphism.
5. Never introduce decorative shadows.
6. Never turn every section into a card.
7. Never place every component inside a bordered container.
8. Never create unnecessary floating panels.
9. Never introduce arbitrary accent colors.
10. Never use oversized headings in dashboard pages.
11. Never use excessive rounded corners.
12. Never add decorative animations.
13. Never introduce inconsistent spacing.
14. Never create multiple versions of the same shared component without a reason.
15. Always use the shared color tokens.
16. Always support light and dark themes.
17. Always use subtle separators where needed.
18. Always prioritize the content over decoration.
19. Always preserve accessibility.
20. Always maintain responsive layouts.
21. Always use Radix UI for appropriate accessible interaction primitives.
22. Always ensure that controls have real functional behavior.
23. Always preserve the established design when adding new features.
24. Do not redesign existing pages unnecessarily when implementing a new feature.
25. Do not introduce visual effects that conflict with the flat, cardless design philosophy.
26. Never use a modal. Confirm inline.
27. Never use a radius other than 6px.
28. Never link to a page that does not exist.

## Owner decisions

These look like common patterns, but the project owner asked for them, and each has a reason:

- **Page lines.** They are the real edges of the layout, not a pattern behind the content.
- **Phosphor icons.** Used only for actions that already have a shared meaning. The logo and drawings are original.
- **Dark by default.** Light and System ship with it and get equal attention.
- **Project picker in the header.** Small, and beside the navigation. Not in the sidebar, and not a large list on phones.
- **Theme as one row of icons** in the account menu, in place of three rows of text. The settings page keeps its theme cards.
- **Two layouts, chosen by each person.** Some people want lines that are easy to read, others want to see a list and its details at once.
- **Devices are not in the account menu.** They are a page in the settings.
- **Split screen for every signed-out page.** Chosen by the owner from the drawn options.
- **Deleted projects stay for 30 days.** Chosen by the owner over deleting at once.
- **Media in three columns.** The owner asked for folders, files and details side by side. Lines divide them, and there are still no cards.
- **New files are private** until published content shows them. Chosen by the owner.

---

# 26. Final Design Definition

Rushwork must be a modern, professional, flat, cardless, content-first application.

Its visual identity should be established through neutral solid backgrounds, a carefully defined light and dark color system, consistent typography, predictable spacing, shallow visual hierarchy, subtle separators, and functional interactive states.

The application should have an attached and collapsible sidebar, a compact workspace header, and a spacious main content area.

Every page should feel like part of the same continuous workspace.

The interface should avoid unnecessary cards, containers, borders, shadows, gradients, glows, glass effects, decorative backgrounds, and excessive animations.

The entry editor should prioritize readable text, quick movement between fields, and clear validation.

The overall result should feel closer to a professional developer workspace than a generic administration dashboard.

**The design principle to preserve throughout the entire project is:**

Build the interface around the content and the work users perform. Use structure, typography, spacing, alignment, and subtle separators to establish hierarchy. Do not use decorative containers or visual effects to manufacture hierarchy.

A component should have a visible background, border, or rounded container only when its function genuinely requires one.

The page itself is the primary surface. Everything else should support the content.
