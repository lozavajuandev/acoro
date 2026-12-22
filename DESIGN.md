---
name: Acoro
description: A reception console for everything that reaches a person, in the Mac menu bar. Each source is a line, and a lit lamp means someone is waiting.
colors:
  desk-light: "#E4E5E7"
  desk-dark: "#0A0A0B"
  body-light: "#F0F1F2"
  body-dark: "#17181A"
  plate-light: "#FFFFFF"
  plate-dark: "#1F2022"
  raise-light: "#F6F6F7"
  raise-dark: "#26272A"
  press-light: "#ECEDEF"
  press-dark: "#2C2E31"
  rule-light: "#E6E7E9"
  rule-dark: "#2B2D30"
  line-light: "#D2D4D7"
  line-dark: "#3C3F43"
  edge-light: "#808489"
  edge-dark: "#777B80"
  ink-light: "#141517"
  ink-dark: "#F3F3F4"
  text-light: "#35383C"
  text-dark: "#D4D6D9"
  muted-light: "#5F6368"
  muted-dark: "#A1A5AA"
  lamp-light: "#C98200"
  lamp-dark: "#F0A63A"
  lamp-edge-light: "#9A6400"
  lamp-edge-dark: "#F6C57A"
  hold-light: "#9A6400"
  hold-dark: "#F0A63A"
  scene-light: "#40444A"
  scene-dark: "#868A8F"
  shade-light: "#14171C38"
  shade-dark: "#000000B3"
  menubar-light: "#F7F7F8E0"
  menubar-dark: "#1D1E20E6"
typography:
  title-conversation:
    fontFamily: "ui-serif, New York, Iowan Old Style, Palatino Linotype, Palatino, Georgia, serif"
    fontSize: "24px"
    fontWeight: 400
    lineHeight: 1.2
    letterSpacing: "-0.02em"
  title-calm:
    fontFamily: "ui-serif, New York, Iowan Old Style, Palatino Linotype, Palatino, Georgia, serif"
    fontSize: "22px"
    fontWeight: 400
    lineHeight: 1.25
    letterSpacing: "-0.015em"
  summary:
    fontFamily: "ui-serif, New York, Iowan Old Style, Palatino Linotype, Palatino, Georgia, serif"
    fontSize: "19px"
    fontWeight: 400
    lineHeight: 1.3
    letterSpacing: "-0.012em"
  title-note:
    fontFamily: "ui-serif, New York, Iowan Old Style, Palatino Linotype, Palatino, Georgia, serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.3
    letterSpacing: "-0.005em"
  body:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.45
  control:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "13px"
    fontWeight: 500
  name:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "13px"
    fontWeight: 600
  small:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "12.5px"
    fontWeight: 400
  strip:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "12px"
    fontWeight: 600
    lineHeight: 1.2
  meta:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    fontFeature: "tnum"
  section-label:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "11px"
    fontWeight: 600
  keycap:
    fontFamily: "-apple-system, BlinkMacSystemFont, SF Pro Text, system-ui, Segoe UI, Roboto, sans-serif"
    fontSize: "11px"
    fontWeight: 500
    lineHeight: 1
  command:
    fontFamily: "ui-monospace, SF Mono, Menlo, Consolas, monospace"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  keycap: "4px"
  key: "5px"
  segment: "7px"
  menubar: "8px"
  window: "12px"
  lamp: "50%"
spacing:
  xs: "4px"
  sm: "8px"
  row: "10px"
  md: "12px"
  gutter: "16px"
  calm: "18px"
  xl: "24px"
  xxl: "32px"
components:
  button-primary:
    backgroundColor: "{colors.ink-light}"
    textColor: "{colors.plate-light}"
    typography: "{typography.control}"
    rounded: "{rounded.key}"
    padding: "0 10px"
    height: "30px"
  button-primary-dark:
    backgroundColor: "{colors.ink-dark}"
    textColor: "{colors.plate-dark}"
  button-key:
    backgroundColor: "{colors.plate-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.control}"
    rounded: "{rounded.key}"
    padding: "0 10px"
    height: "30px"
  button-key-dark:
    backgroundColor: "{colors.plate-dark}"
    textColor: "{colors.ink-dark}"
  button-key-hover:
    backgroundColor: "{colors.raise-light}"
  button-key-hover-dark:
    backgroundColor: "{colors.raise-dark}"
  keycap:
    textColor: "{colors.muted-light}"
    typography: "{typography.keycap}"
    rounded: "{rounded.keycap}"
    padding: "0 3px"
    height: "18px"
  keycap-dark:
    textColor: "{colors.muted-dark}"
  lamp-on:
    backgroundColor: "{colors.lamp-light}"
    rounded: "{rounded.lamp}"
    size: "8px"
  lamp-on-dark:
    backgroundColor: "{colors.lamp-dark}"
  group-strip:
    backgroundColor: "{colors.body-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.strip}"
    padding: "0 16px"
    height: "30px"
  group-strip-dark:
    backgroundColor: "{colors.body-dark}"
    textColor: "{colors.ink-dark}"
  line-row:
    backgroundColor: "{colors.plate-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.body}"
    padding: "10px 16px"
  line-row-dark:
    backgroundColor: "{colors.plate-dark}"
    textColor: "{colors.ink-dark}"
  line-row-hover:
    backgroundColor: "{colors.raise-light}"
  line-row-hover-dark:
    backgroundColor: "{colors.raise-dark}"
  line-row-open:
    backgroundColor: "{colors.press-light}"
  line-row-open-dark:
    backgroundColor: "{colors.press-dark}"
  reply-field:
    backgroundColor: "{colors.plate-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.body}"
    rounded: "{rounded.key}"
    padding: "8px 10px"
  reply-field-dark:
    backgroundColor: "{colors.plate-dark}"
    textColor: "{colors.ink-dark}"
  command-block:
    backgroundColor: "{colors.plate-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.command}"
    rounded: "{rounded.key}"
    padding: "9px 11px"
  command-block-dark:
    backgroundColor: "{colors.plate-dark}"
    textColor: "{colors.ink-dark}"
  status-footer:
    backgroundColor: "{colors.body-light}"
    textColor: "{colors.muted-light}"
    typography: "{typography.meta}"
    padding: "8px 16px"
    height: "40px"
  status-footer-dark:
    backgroundColor: "{colors.body-dark}"
    textColor: "{colors.muted-dark}"
  panel:
    backgroundColor: "{colors.plate-light}"
    textColor: "{colors.ink-light}"
    rounded: "{rounded.window}"
    width: "384px"
  panel-dark:
    backgroundColor: "{colors.plate-dark}"
    textColor: "{colors.ink-dark}"
  sidebar:
    backgroundColor: "{colors.body-light}"
    textColor: "{colors.text-light}"
    padding: "12px 10px"
    width: "200px"
  sidebar-dark:
    backgroundColor: "{colors.body-dark}"
    textColor: "{colors.text-dark}"
  sidebar-line-active:
    backgroundColor: "{colors.press-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.name}"
    rounded: "{rounded.key}"
    height: "30px"
  sidebar-line-active-dark:
    backgroundColor: "{colors.press-dark}"
    textColor: "{colors.ink-dark}"
  segmented:
    backgroundColor: "{colors.body-light}"
    textColor: "{colors.muted-light}"
    typography: "{typography.small}"
    rounded: "{rounded.segment}"
    padding: "2px"
  segmented-selected:
    backgroundColor: "{colors.plate-light}"
    textColor: "{colors.ink-light}"
    rounded: "{rounded.key}"
    height: "26px"
---

# Design System: Acoro

## Overview

**Creative North Star: "Consola de recepción"**

Acoro is the reception console for everything that reaches a person. It borrows from attendant consoles and key-telephone sets. Each source is a line, and each conversation is a line key. A lit lamp means someone is waiting. Holding a line means snoozing it, releasing a line means it is done, and rest hours are night service. The surfaces read as office equipment: a gray body holding white keys, labeled strips, 1px rules and keycaps printed beside every quick action. It is a work tool in Superhuman's register, with speed, visible shortcuts and a premium finish. Nothing is decorated or playful.

The working surfaces are dense and monochrome. Each view opens with one sentence set in New York, and everything else is SF Pro. Lamp amber is the only color, and it says only one thing. Sources carry no color of their own. A source is told apart by its stroke icon and its name. The landscape appears only in calm moments: when everything is done, at the day close and during rest hours. It is engraved in gray horizontal lines and never appears inside a list. The one authored motion is the landscape scanning outward from the horizon when the last line is released.

Acoro is Atempo's sibling. It is inspired by Atempo but is not a copy of it. Only two things carry over: the serif titles and the landscape in calm moments. The landscape is redrawn in Acoro's own gray horizontal lines, and its sun and moon are drawn in outline. Atempo's mark appears in the mock menu bar only to identify the sibling app. It is not part of Acoro's system. Acoro rejects the generic SaaS inbox, with its blue accent, logo tiles, avatars and red badges. It also rejects the earlier build that copied Atempo, with its warm paper, stipple and sunrise mark.

The system follows the macOS appearance by default. Light or Dark can also be chosen, and theme changes are instant. The build is code-led: no shipping rasters were generated. The captures in `.impeccable/review/` are review evidence only.

**Key Characteristics:**
- Cool office-equipment neutrals in light and dark pairs. The only hue is lamp amber, and it appears only on lamps.
- Lamps in three states (lit, held and off), told apart by fill and stroke as well as color.
- New York for sentence titles only. SF Pro for everything else, with tabular figures for every time and count.
- Every quick action shows its key on a printed keycap. Approvals have no shortcut.
- Recessed gray strips label each group, and rows read as line keys.
- Calm moments show a gray scanline landscape with an outline sun or moon. It is never shown in a list.

## Colors

The palette is cool gray office equipment with a single indicator color. Each role has a light value and a dark value, and the two values are paired in CSS with `light-dark()`.

### Primary
- **Lamp Amber** (lamp-light / lamp-dark): this color means that someone is waiting, and nothing else. It is the fill of a lit lamp. The ring of a held lamp has its own role, Hold. Amber never appears on text, buttons, focus rings, icons or the mark. The light value replaced an earlier #C27A0A, which at 8px on white read as ochre rather than a lamp. The current light value holds 3.15:1 on white.
- **Lamp Edge** (lamp-edge-light / lamp-edge-dark): the 1px border of a lit lamp. It gives the lamp a defined edge in light mode, at 5.0:1 on white and 4.27:1 on a pressed row.
- **Hold** (hold-light / hold-dark): the 2px ring of a held lamp. In light mode it takes the lamp edge value, because an amber ring measured 2.69:1 on a pressed row, below the 3:1 floor for a signal that is not text. In dark mode it is the lamp amber itself. On a pressed row, its hardest background, it holds 4.27:1 in light and 6.63:1 in dark.

### Neutral
- **Desk** (desk-light / desk-dark): the surface behind the panel and window. It is mock chrome, standing in for the macOS desktop.
- **Console Body** (body-light / body-dark): the gray body of the console. It is used for group strips, the status footer, the window toolbar, the sidebar and the segmented control track.
- **Key Plate** (plate-light / plate-dark): the white key surface. It is used for the panel, the window, rows, buttons, fields and the command block. It is also the text color on the ink primary button.
- **Raised** (raise-light / raise-dark): the hover state for rows, keys and sidebar lines.
- **Pressed** (press-light / press-dark): the open row, its reply area, the current row in the window list and the active sidebar line. A pressed key stays down.
- **Rule** (rule-light / rule-dark): the 1px dividers between rows and groups, and inside the footer and conversation.
- **Line** (line-light / line-dark): the 1px borders of keys, fields, keycaps, the panel, the window and the columns.
- **Edge** (edge-light / edge-dark): the border of keys on hover and the gray ring of an unlit lamp. It holds at least 3:1 on every row background (plate, body, raised and pressed), so an unlit lamp never fades out. The pressed row is the hardest case, at 3.21:1 in light and 3.20:1 in dark.
- **Ink** (ink-light / ink-dark): names, titles and key labels, the primary button fill and the focus outline.
- **Text** (text-light / text-dark): previews and message bodies.
- **Muted** (muted-light / muted-dark): times, channels, counts, keycap labels, placeholders, calm sub-lines and the footer.
- **Scene Gray** (scene-light / scene-dark): the one color of the landscape. In dark mode it stays a mid-gray, below the muted text, so the landscape is never the brightest thing in the panel.
- **Shade** (shade-light / shade-dark): the color of every shadow.
- **Menu Bar Glass** (menubar-light / menubar-dark): the translucent fill of the simulated macOS menu bar. It is mock chrome.

### Measured Contrast
| Element | Pair | Light | Dark |
|---|---|---|---|
| Secondary text | muted on plate | 6.05 | 6.58 |
| Preview text | text on plate | 11.78 | 11.20 |
| Selected row | muted on press | 5.16 | 5.50 |
| Sidebar counts | muted on body (on plate at 390px) | 5.35 (6.05) | 7.17 (6.58) |
| Primary button | plate on ink | 18.27 | 14.70 |
| Lamp fill | lamp on white | 3.15 | — |
| Lamp edge | lamp-edge on white | 5.0 | — |
| Lamp edge | lamp-edge on a pressed row | 4.27 | 8.55 |
| Held ring | hold on a pressed row | 4.27 | 6.63 |
| Off ring | edge on a pressed row | 3.21 | 3.20 |
| Landscape gray | scene on plate | — | 4.69 |

### Named Rules
**The One Lamp Rule.** Amber is used only on lamps, and a lamp means only "someone is waiting". If a new element needs emphasis, use ink, weight or position. Never use amber for it.

**The Uncolored Lines Rule.** Sources have no color of their own. A source is told apart by its 12–16px stroke icon and its name. There are no per-service tints, logo tiles or brand colors.

**The Not By Color Alone Rule.** Every state has a second cue. Lamps differ in fill and stroke, the active sidebar line changes weight, and the open row changes background and shows its full message.

## Typography

**Display Font:** New York (`ui-serif`), falling back to Iowan Old Style, Palatino and Georgia
**Body Font:** SF Pro (`-apple-system`), falling back to system-ui, Segoe UI and Roboto
**Mono Font:** SF Mono (`ui-monospace`), used only for an agent's command

**Character:** SF Pro does the work, and New York speaks one sentence per view. The pairing is a native Mac tool with a single human line on top. The build sets `font-synthesis: none` and uses antialiased smoothing.

### Hierarchy
- **Conversation title** (New York 400, 24px, 1.2, -0.02em, balanced): the h2 at the top of the window's conversation.
- **Calm title** (New York 400, 22px, 1.25, -0.015em, balanced): the sentence in a calm moment, such as "Todo al día.", "Cierre del día" or "Acoro descansa hasta el lunes a las 8:00." In the window list's clear state the same sentence uses the summary size, 19px.
- **Summary** (New York 400, 19px, 1.3, -0.012em, balanced): the panel's opening sentence, such as "Tres personas y dos agentes te esperan."
- **Note title** (New York 400, 15px, 1.3, -0.005em): the titles of the mockup's annotation notes.
- **Body** (SF Pro 400, 13px, 1.45): previews, messages (max 68ch) and fields.
- **Name** (SF Pro 600, 13px): the person on a row, the message author and the active sidebar line.
- **Control** (SF Pro 500, 13px): button labels, links and answered states.
- **Small** (SF Pro 400, 12.5px): conversation meta, the "Por qué está aquí" line, segmented labels and the menu bar.
- **Strip** (SF Pro 600, 12px, 1.2): group strip titles, with the count at 500 in muted.
- **Meta** (SF Pro 400, 12px, tabular): times, channels, the footer and the "Lo demás" line.
- **Section label** (SF Pro 600, 11px, muted, sentence case): the sidebar label "Fuentes".
- **Keycap** (SF Pro 500, 11px, 1): shortcut labels.
- **Command** (SF Mono 400, 12.5px, 1.5, wraps anywhere): the full command an agent asks to run.

### Named Rules
**The One Sentence Rule.** New York is for sentence titles only: the panel summary, the calm-moment h2, the conversation h2 and note titles. Labels, strips, buttons, names and counts are always SF Pro.

**The Tabular Clock Rule.** Every time and count uses `font-variant-numeric: tabular-nums`. That covers row times, strip counts, sidebar counts, message times, the menu bar clock and note numbers.

**The Mono Means Command Rule.** Monospace appears only for an agent's command. It is never used for decoration, IDs or code-flavored labels.

## Layout

The menu bar panel is a fixed 384px column. It holds the summary sentence or a calm scene, then the group strips "Te necesitan", "Agentes" and "Lo demás", then the status footer. The panel uses a 16px gutter. Rows have 10px vertical padding and a 12px gap after the 8px lamp column. The open row's reply area indents to 36px so it aligns with the row text. Calm content uses 18px padding.

The window uses three columns: a 200px sidebar, a 248px list and the conversation. At 880px and below the columns become 168px and 220px. The conversation has 20px by 24px padding and a 14px vertical rhythm. The mockup stage places the notes beside the panel in a 32px gap, and each note aligns with the strip it explains.

Under 640px everything stacks. The panel comes first and the notes follow it. Strips then carry a muted "Nota 1" marker, and each note carries its plain numeral. Keycaps and the ⌘K hint are hidden, because there is no physical keyboard. Buttons grow to a 36px minimum height. The sidebar becomes one horizontal row of lines on plate. It scrolls sideways and fades out over its last 36px.

Spacing steps as built: 4, 8, 10, 12, 16, 18, 24 and 32px. Action rows use an 8px gap and sit 10px below their content, or 14px below it in calm moments.

## Elevation & Depth

Depth is tonal inside the surfaces and shadowed only on the two floating surfaces. Inside, the console body (gray) sits below the key plate (white): strips and the footer are recessed, and the open row is pressed. The panel and the window are the only elevated objects. The segmented control's selected key has a 1px lift. Every shadow uses the shade color.

### Shadow Vocabulary
- **Panel** (`box-shadow: 0 24px 48px -24px var(--shade), 0 2px 8px -4px var(--shade)`): the menu bar panel.
- **Window** (`box-shadow: 0 32px 60px -32px var(--shade), 0 2px 8px -4px var(--shade)`): the full window.
- **Selected segment** (`box-shadow: 0 1px 2px var(--shade)`): the chosen option in a segmented control.

### Named Rules
**The Two Floats Rule.** Only the panel and the window cast shadows. Rows, strips, buttons and fields are flat and separated by 1px rules. There are no bevels, nested cards or colored side borders.

## Shapes

Corners scale with the object: keycaps use 4px, keys and fields 5px, the segmented track 7px, the menu bar 8px, and the panel and window 12px. Lamps are 8px circles. Every border and divider is 1px, except the held lamp's 2px ring in the hold color. Icons are thin strokes at 1.4px (1.25px in the menu bar and 1.5px for 12px source icons), with round caps and joins and no fill. The only exception is the lit lamp of the mark.

## Components

### Lamps (signature)
A lamp is an 8px circle and the only carrier of color.
- **Lit** (`.lamp.on`): a lamp fill with a 1px lamp-edge border, meaning someone is waiting.
- **Held** (`.lamp.hold`): a 2px ring in the hold color with no fill, meaning the line was snoozed.
- **Off** (`.lamp`): a 1px edge-gray ring, meaning nothing is waiting.
- **Where:** on panel and window rows, on each source line in the sidebar (lit when that source has open conversations) and on the "Lo demás" line, which stays off.

### Key hints
Every quick action prints its key on a keycap. The keycap is built from `::after` with `content: attr(data-key)`. It is at least 18px wide and 18px tall, with a 1px line border, 4px corners and a muted 11px label set 7px after the button text. On the ink button the keycap uses plate at 32% for the border and 78% for the label.
- The keycaps as built are Enviar ⌘↩, Hecho E, Posponer S and ⌘K in the search field.
- Permitir una vez and Rechazar have equal weight and no shortcut.
- The keycap box is reserved for shortcut keys. Note numbers are plain muted numerals, and narrow-screen strip markers read "Nota 1".
- Keycaps are hidden under 640px.

### Buttons
Buttons are keys: flat, bordered and labeled.
- **Shape:** gently squared (5px), with a 30px minimum height (36px under 640px) and 10px side padding.
- **Primary:** an ink fill with plate text at weight 500. There is one per view, for the action that finishes the task, such as Enviar or Pasar al lunes. On hover the fill mixes to 86% ink. While pressed it mixes to 76% ink.
- **Key (secondary):** a plate background, 1px line border and ink text. On hover the border turns edge and the fill turns raise. Background and border take 0.2s on the console ease.
- **Link:** a 1px underline at 45% opacity, offset 0.28em, that becomes solid on hover. It is used for Deshacer, Ver de todos modos, Volver al descanso, Mostrar, Reabrir and Traer ahora.
- **Focus:** a 2px ink outline offset by 2px. Rows draw it inset at -2px, and fields offset it by 1px.

### Group strips
Each group is a recessed, labeled strip, like the label above a row of line keys. The strip is at least 30px tall, with 16px padding, the console body fill and 1px rules above and below. The title is set at 12px 600 in ink, followed by the count at 500 in muted tabular figures.

### Line-key rows
- **Structure:** a three-column grid. The first column is the lamp. The second is the label: the person in 600 ink, then the 12px source icon and channel in muted, then a one-line preview in text color. The third is the time in muted tabular figures ("ahora", "5 min", "1 h").
- **States:** hover uses raise. The open row in the panel and the current row in the window use press. The open row shows the full last message, wrapped, with its reply area pressed below it. Agent approvals stay open.
- **Window list:** the time is pinned to the top right, and the name, channel and preview stack.

### Reply field and actions
The reply field has a plate fill, a 1px line border and 5px corners. It is at least 36px tall and grows with its content. The placeholder is muted and names the person ("Responder a Laura Méndez"). When the answer lands in a thread or goes through another program, a muted line under the field says so before it leaves. The actions below it are Enviar ⌘↩ (ink), Hecho E and Posponer S.

### Approval block
The approval block shows the agent's full command in a bordered monospace plate. The command wraps and is never truncated. The folder sits below it in meta ("En ~/proyectos/tienda-web"). Below that come two keys of equal weight, Permitir una vez and Rechazar. After an answer, the keys become an inline state with a check or cross icon, the words and the time.

### Day-close sorting
In the day close, every line that can wait collapses into one muted line of names ("Laura Méndez, Andrés Ruiz y Camila Torres"). Only agent permissions stay as rows, because they expire. The calm block above the strips states the count and offers Pasar al lunes (ink) and Revisar ahora.

### Status footer
The status footer is the panel's last line, a live status region on the console body. It is at least 40px tall and set at 12px in muted. It reports the last action ("Hecho: Laura Méndez", "Pospuesto hasta el lunes: …"). An ink Deshacer link sits at the right whenever the action can be undone. At rest it reads "Conectado a 4 fuentes".

### Window
- **Toolbar:** sits on the console body and holds three 12px gray window dots and a search field up to 360px wide. The field is 28px tall, with a ⌘K keycap and the placeholder "Buscar en todo, con o sin tildes".
- **Sidebar:** the console body, with Bandeja, Pospuestas and Hechas (stroke icons), then the label "Fuentes", then one line per source with its lamp. Agents have one line each, under their own name (Codex, Claude Code), never under the app that runs them. That line lists the agent's threads: the thread is the name and its project the second line. Counts are muted and tabular. The active line is pressed, in ink at 600. During rest hours a muted moon line sits at the bottom.
- **Conversation:** the serif title, then the meta line (source and person), then "Por qué está aquí: …" above a rule. Messages follow with the author at 600 and a tabular time, then attachments as bordered chips, then the reply or approval at the bottom.

### Menu bar mark
The mark is three lamps drawn as thin outline circles in a triangle. When someone needs the person, the top lamp fills. In rest hours the mark becomes an outline crescent moon. It never shows a number. In the menu bar the mark is a monochrome template icon, so its filled lamp is drawn in the current menu bar color, not amber. Its accessible label puts the state into words.

### Mock chrome
The segmented controls (Momento and Apariencia), the simulated macOS menu bar and the annotation notes belong to the mockup, not to the product. The segmented control has a 7px track on body with a 2px inset. Its options are 26px tall with 5px corners, and the selected option sits on plate with a 1px lift. Arrow keys move between options.

### Calm landscape (signature)
The landscape appears only in calm moments. "Day" shows when everything is done, "dusk" at the day close and "night" in rest hours. It is 150px tall in the panel, 112px while the day close is sorting, and 140px in the window's clear list. It is drawn on canvas in scene gray only:
- **Mountains:** horizontal scanlines from the top of the canvas down to the horizon at 0.66 of its height. The line pitch is 3×dpr. Each line is cut into runs whose thickness follows the tone, up to 0.8 of the pitch, quantized to steps of dpr/4. A run shorter than 3×dpr takes a neighbor's thickness if it touches one. If it stands alone it is dropped, and a gap of that length is closed. The sky stays clean. The near hills weigh more than the far range, and the high peak on the right keeps a thin lit crest line. The peak's fold frequency is tied to the pitch, so one fold spans five line pitches at any width. Lines fade out over the left 12% and the right 8%.
- **Lake:** dashed lines below the horizon. They spread apart toward the front and their thickness reflects the mountains. A glint column runs at 36% of the width (30% at night).
- **Sun:** an outline circle with a 1.25×dpr stroke, clipped to the sky. Its radius is 0.1 of the height for day and 0.13 for dusk. At dusk it sits low, so the ridge cuts it.
- **Moon:** an outline crescent with the same 1.25×dpr stroke, plus 14 one-dpr stars at 55% opacity.

### Motion
There is one authored motion. When the last line is released, the landscape's lines scan outward from the horizon over 1600ms. The reach follows an exponential ease-out (`1 − 2^(−10t)`), the system's `cubic-bezier(.16,1,.3,1)`. Meanwhile the sun rises about 10px and the water dashes settle from a slight sway. The calm text arrives over 0.9s on the same ease, from 4px below with a fade, and each following line is delayed 0.12s. Buttons transition background and border in 0.2s. Theme switches are instant. Reduce Motion turns off every animation and transition and keeps the landscape still.

## Do's and Don'ts

### Do:
- **Do** keep Acoro inspired by Atempo and never a copy. Only the serif titles and the landscape in calm moments carry over, and the landscape is redrawn in gray horizontal lines with an outline sun and moon.
- **Do** keep it corporate and tool-like, in Superhuman's register: speed, visible shortcuts and a premium finish.
- **Do** print the key beside every quick action on a 4px keycap, and keep the keycap box for shortcut keys only.
- **Do** use lamps (lit, held, off) as the only signal that someone is waiting, with fill and stroke as well as color.
- **Do** tell sources apart by their stroke icon and name.
- **Do** keep one ink primary button per view and give approvals two equal keys with no shortcut.
- **Do** show an agent's full command and folder, wrapped and never truncated.
- **Do** keep the landscape to calm moments (all caught up, day close, rest), in scene gray only.
- **Do** use tabular figures for every time and count.
- **Do** keep theme switches instant and keep everything still under Reduce Motion.

### Don't:
- **Don't** use Atempo's warm paper and ink, its stipple, its sunrise mark, its typefaces (Acoro's serif is New York) or per-source tints. Atempo's mark may appear only to identify the sibling app.
- **Don't** add red badges, unread counters, streaks, scores or per-service colors. The mark never shows a number.
- **Don't** use amber anywhere but a lamp.
- **Don't** decorate or make anything playful: no gradients, illustrations, mascots, avatars or logo tiles.
- **Don't** put the landscape inside a list of messages.
- **Don't** use New York for labels, strips, buttons or counts, and don't use monospace for anything but a command.
- **Don't** use bevels, nested cards, colored side borders or shadows on anything but the panel and the window.
