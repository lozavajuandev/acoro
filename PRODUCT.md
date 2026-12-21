# Acoro

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Tauri 2 with React and TypeScript views, and a Rust core with SQLite (SQLCipher, FTS5) and the system keychain. Decided on 19 December 2026 (`docs/plan.md`, D1 to D5). On macOS the views render in the system WebKit view, so SF Pro and New York are available as system fonts. macOS 14 or later comes first; Windows and Linux follow in phase 6. The app lives in `apps/desktop` and the website is maintained separately. The clickable mockup `docs/boceto.html`, with fictitious data, is the approved reference for the interface.

## Users

People who work on a Mac and get messages from several places at once: email, a work chat such as Mattermost, WhatsApp, and sessions with coding agents (Claude Code, Codex) or chats with models. They want one calm place in the menu bar to see what needs them, reply and close the day, without opening each app. A second audience writes connectors for other sources, in any language.

## Product Purpose

Acoro gathers email, work chat, WhatsApp and agent sessions into one local inbox in the Mac menu bar. From there a person replies, archives, snoozes, and approves or rejects what an agent asks. It succeeds when the person stops checking each app, answers what needs them, and can stop for the day without guilt.

## Positioning

Open source and local: no server, no account and no telemetry. In the plan's research no open desktop app combined email, work chat, WhatsApp and agents. Triage uses fixed rules, not AI, and every conversation says why it is where it is. Nothing is sent, approved or marked read without the person's action. Acoro is a sibling of Atempo, an open source Mac app for focus and time: both apps share one calm language.

## Operating Context

- It lives in the menu bar. A click or a global shortcut opens a panel with three groups: *Te necesitan* (needs you), *Agentes* and *Lo demás* (everything else). Replies are written in the same row.
- The full window holds long email, attachments, search and settings: sources on the left, the list in the middle and the conversation on the right.
- Keyboard: `J` and `K` to move, `R` reply, `E` done, `S` snooze, `⌘K` search or jump, `⌘↩` send.
- It is glanced at between tasks all day and sits next to Atempo in the same menu bar.
- Discreet mode shows only the source and the count, for meetings and shared screens.

## Capabilities and Constraints

- Sources in build order: Mattermost (phase 1), email over IMAP and SMTP (phase 2), agents over ACP and model APIs (phase 3), and WhatsApp as a linked device, off by default (phase 4). Telegram and Slack join for 1.0.
- Calm features, confirmed on 21 December 2026:
  - **Menu bar icon:** shows only a dot when something needs the person. The panel shows the count. A setting can add the number to the icon.
  - **Rest hours:** outside the chosen schedule, nights and weekends included, Acoro sends no notifications, except from people the person marks. On return, one summary.
  - **Day close:** at a chosen time Acoro shows what is pending and offers to move it to the next working day. Agent permissions stay visible because they expire.
  - **Landscape in calm moments:** the family's mountains and lake, drawn in Acoro's own gray lines, appear when the inbox is clear, at the day close (at dusk), during rest hours (under the moon) and at the welcome. Never inside a list of messages.
- AI drafts arrive in phase 3, off by default for each account, with what the person already pays for where the provider allows it: their subscription, an API key or a local model (D19). A draft never leaves without the person. Summaries and suggested rules wait for phase 7. Spanish and English from phase 1.
- Not yet decided: default rest hours and close time, how people are chosen to break rest hours, and how the welcome flow looks.

## Brand Commitments

- **Name:** Acoro, from *a coro*, "in chorus": many voices at once. Confirmed on 21 December 2026, knowing that an unrelated iPhone app with the same name exists (Shenzhen Lingke Technology, App Store, Productivity, since November 2026). In an app store the name would need a suffix. A formal trademark search is due before 1.0.
- **Family, not a copy:** Acoro is inspired by Atempo, its sibling, but must not look like a copy of it. It should feel more corporate and more like a work tool (the user, 21 December 2026). From Atempo it keeps only the serif titles and the landscape in calm moments. It does not use Atempo's warm palette or its sunrise mark. The reference for feel is Superhuman: speed, visible keyboard shortcuts and a premium finish. Nothing is decorated or playful. Atempo's calm language stays binding: no streaks, scores, scolding or moral judgments.
- **Sources:** the names and logos of WhatsApp, Claude and the rest only identify a source. They never appear in the product name or mark.

## Evidence on Hand

- `PLAN.md` (the full plan, in Spanish), `NOMBRES.md` (name research) and `boceto.html` (clickable mockup with fictitious people and messages).
- Atempo's DESIGN.md and PRODUCT.md in its repository, and the palette of its website.
- No users, testimonials, metrics or screenshots of a real build exist. Do not invent them.

## Product Principles

1. **Calm over completeness.** Only what needs the person interrupts. Everything else waits quietly and says so.
2. **The person acts.** Nothing is sent, approved or marked read in a source without their action.
3. **Local and honest.** No server, account or telemetry. Every conversation explains why it is there.
4. **Rest is part of the work.** Rest hours and the day close protect time off, with no streaks, scores or guilt.
5. **Family, not a copy.** The same quiet language as Atempo, with a look of its own.

## Accessibility & Inclusion

VoiceOver, full keyboard, scalable text and Reduce Motion: landscapes stay still. No state is told by color alone. Sentence case. Spanish and English.
