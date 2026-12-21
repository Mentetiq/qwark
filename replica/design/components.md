# Qwark Rust rebuild — component specs

All values come from `replica/design/tokens.css` (generated from `tokens.json`).
Colour contrast is gated by `contrast.py`: 25 light pairs + 25 dark pairs, zero AA
failures (`contrast-report.txt`, `contrast-report-dark.txt`). The visual language
is "tide spark": warm paper light theme, ink-teal dark theme, bioluminescent aqua
accent, a small spark mascot that rests in the corner and unfolds into a compact
chat panel. It deliberately does not copy the original's red/paper palette, its
mascot drawing or its Fluent icon glyphs.

## Token roles

| role | light | dark | used for |
| --- | --- | --- | --- |
| `bg` | `#F2F5F2` | `#081114` | page/stage background |
| `surface` | `#FFFFFF` | `#0E1A1E` | panel, settings window base |
| `surface-raised` | `#FFFFFF` | `#13262B` | cards on muted surfaces |
| `surface-muted` | `#E7EEEB` | `#13262B` | sidebar, wells, skeleton base |
| `card` | `#FFFFFF` | `#102026` | settings cards, assistant bubbles |
| `accent-soft` | `#D9F2EC` | `#12352F` | selected rows, soft labels, active chips |
| `text` | `#12201C` | `#E7F3EF` | body and headings |
| `text-muted` | `#4E625B` | `#9BB2AC` | secondary copy, placeholders, meta |
| `accent` | `#0C6B5F` | `#2DD4BF` | primary action, links, focus, active state |
| `accent-hover` | `#09564C` | `#5CE6D2` | primary hover / active |
| `on-accent` | `#FFFFFF` | `#03231E` | text on accent |
| `danger` / `on-danger` / `danger-bg` | `#A62A22` / `#FFFFFF` / `#FBE9E7` | `#FF9B91` / `#2B0A08` / `#3A1B1B` | destructive buttons, error bubbles |
| `success` | `#146C4A` | `#6EE7B7` | healthy status pills |
| `warning` / `warning-bg` | `#7A4F00` / `#FFF3D6` | `#F5C26B` / `#3A2E12` | caution states, test warnings |
| `border-input` | `#5E746C` | `#5F7B84` | input borders (≥3:1 on bg/surface) |
| `border` | `#D5DFDA` | `#22383F` | cards and dividers (decorative) |
| `border-strong` | `#A7B8B1` | `#3A555E` | hover borders, separators |
| `focus` | `#0C6B5F` | `#5EEAD4` | 3px focus-visible ring |

Type: Manrope variable first, Segoe UI Variable fallback. Scale: xs 11/16,
sm 13/19, base 15/22, md 17/25, lg 21/28, xl 28/34, display 38/44. Root text scale
is multiplied by `--text-scale` from the `ui.text_size` setting (small 0.92,
medium 1, large 1.1). Spacing uses a 4px base with 2px/6px/10px/14px helpers.
Radii: xs 6, sm 10, md 14, lg 20, xl 28, pill 999. Motion: fast 140ms, base 220ms,
slow 380ms, spring curve for mascot and panel entrance; disabled under
`prefers-reduced-motion` or `ui.power_save`.

Tailwind mapping lives in `replica/design/tailwind.config.js` (colours map to CSS
variables, not hex). The shipped UI is plain CSS modules using the same variables,
so there is no Node build in production.

## Button

```
Button
  variants  primary (accent / on-accent), secondary (surface + border-strong, text),
            ghost (transparent, text-muted → text on hover), danger (danger / on-danger),
            icon (square 36px ghost/secondary), chip (accent-soft + accent, pill)
  sizes     sm 30px (icon 30), md 38px, lg 46px
  states    default, hover, active (translateY 1px), focus-visible (3px focus ring, 2px offset),
            disabled (opacity .48, not-allowed), loading (spinner + label kept in DOM)
  tokens    bg accent, text on-accent, radius sm, font sm/650, gap space-8
  a11y      real <button type="button|submit">, aria-busy while loading, aria-label for icon-only
            buttons, visible focus ring, disabled attr; spinner is aria-hidden
  used on   all screens
```

## Input / Textarea / Select

```
Field
  variants  text, password (show/hide toggle optional), search (leading icon),
            textarea (auto-height composer, 1–6 rows), select (native select + custom chevron)
  sizes     sm 34px, md 42px; textarea min 44px, composer max 148px
  states    default (border-input 1px, surface), hover (border-strong), focus (2px accent border +
            focus ring), filled, error (danger border + message), disabled (surface-muted)
  tokens    bg surface, text, placeholder text-muted, radius sm, font base
  a11y      every input has a real <label> (visible or sr-only), aria-invalid + aria-describedby on
            error, native select for keyboard, search input type="search", password uses
            autocomplete="off" and never echoes saved keys
  used on   S01, S03, S05, S08, S10, S12
```

## Toggle switch

```
Toggle
  sizes     42×24 track, 18px thumb
  states    off (surface-muted track + border-strong thumb), on (accent track + on-accent thumb),
            hover, focus-visible, disabled
  tokens    accent, on-accent, radius pill, motion base
  a11y      <button role="switch" aria-checked="true|false">, Space/Enter toggles, label via
            aria-labelledby pointing at the setting label
  used on   S06, S07, S11
```

## Slider

```
Range
  states    default (4px track, accent filled side, 18px thumb with on-accent hole), hover,
            focus-visible, disabled
  tokens    accent, surface-muted, border-strong, radius pill
  a11y      native <input type="range" min max step>, value read-out in <output for>, keyboard
            arrows/Home/End, aria-valuetext with unit
  used on   S07
```

## Choice card

```
ChoiceCard
  variants  radio card (mode, address, language, theme)
  states    default (card, border), hover (lift 1px, border-strong), selected (accent border 2px,
            accent-soft background, check badge), focus-visible
  tokens    card, accent, accent-soft, radius md, shadow card
  a11y      real <input type="radio"> inside <label> (visually hidden but focusable), fieldset/legend
            for the group
  used on   S01, S06, S08
```

## Mascot

```
Mascot
  states    idle (breathing 4.6s, blink 5.2s), hover (eyes open, slight lift, label pill),
            listening (expanding aqua rings, open eyes, lifted antenna), thinking (three orbiting
            dots, eyes glance up), speaking (three equalizer bars, mouth moves), reduced-motion
            (static with a subtle state ring, no transform animation)
  sizes     hero 132px (onboarding), corner 66px inside 86px hit area, mini 44px (empty states)
  tokens    --mascot-body-a/b, --mascot-belly, --mascot-ink, --mascot-cheek, --mascot-spark,
            --mascot-glow, --decor-glow; drawn as inline SVG with tokens, never a copied asset
  a11y      a real <button> with aria-label ("Open Qwark" / state), aria-expanded for panel,
            Enter/Space open, right-click (contextmenu) opens settings; state also in a live
            status pill, not colour alone
  used on   S01, S02, S03, S15
```

## Chat bubble

```
Bubble
  variants  user (accent bg, on-accent text, tail bottom-right), assistant (card bg, border, text,
            tail bottom-left), error (danger-bg, danger text, border danger, retry hint),
            notification (warning-bg, warning text, bell icon), pending (spinner line)
  states    streaming (blinking caret at the end, aria-live="polite" on a separate status region,
            not every token announced), stopped (meta label), complete, long (wraps anywhere, code
            words break), loading skeleton before history arrives
  actions   under completed assistant bubbles: Replay (speaks again), Copy (clipboard + toast
            "Copied"), Stop for the latest streaming/spoken bubble, confirmation buttons when
            meta.confirmation exists ("Confirm" primary, "Cancel" ghost)
  tokens    radius md (tail corner xs), font base, shadow card
  a11y      message list is role="log" aria-live="polite" aria-relevant="additions text"; each
            message is an <article> with aria-label "You"/"Qwark"; buttons have text+icon; focus
            stays in composer while tokens stream
  used on   S03, S15
```

## Quick chip

```
Chip
  states    default (surface + border, text, pill radius, leading spark icon), hover (accent-soft,
            accent), focus-visible, disabled while streaming
  a11y      <button type="button">, clicking fills + sends the suggestion; hidden once messages exist
  used on   S03
```

## Settings window shell

```
SettingsWindow
  layout    desktop: 1180×800 max 94vw/92vh, radius xl, shadow window, scrim backdrop; sidebar
            248px (brand, section nav with icons, footer version/Local-only pill), main column with
            60px top bar (section title, search field, close), scroll area max 760px content.
            ≤900px: sidebar becomes horizontally scrollable pill tab strip under top bar.
            ≤640px: window fills the viewport, radius 0, top bar wraps.
  states    open, closing (focus restored to opener), section change, search active (flat grouped
            results instead of cards), empty search (friendly "Nothing found" + Clear button)
  a11y      role="dialog" aria-modal="true" aria-labelledby, focus trap, Escape closes, route hash
            reflects the section, sidebar uses <nav> with aria-current="page"
  used on   S05–S14
```

## Settings card and controls

```
SettingsCard
  states    plain (title + description + rows), custom body (keys, memories, integrations),
            search result (highlight style not colour-only), saving (inline opacity), error toast
  rows      label + optional hint on left, control on right; ≤640px stacks vertically; full-width
            controls for text/textarea
  tokens    card, border, radius md, shadow card, section title font lg, row label md
  used on   S05–S13
```

## Key card (Models & keys)

```
KeyCard (single API key)
  states    unconfigured (neutral pill "Not saved"), configured (success pill "Saved" + one mask
            "••••••••1234"), saving, testing (spinner, label kept), test ok (success message),
            test failed (generic localized message, no service name, no key echoed), deleting
            (confirm without any service name); service names never appear in the card
  a11y      password input with label "API key", paste allowed, value cleared after save, key is
            never rendered back, status region aria-live="polite"
  used on   S08, S16

LocalModelCard (fallback row, accent tinted)
  states    static model/endpoint note + "Fallback" accent pill, testing (spinner), test ok,
            test failed (localized copy); no key input, only Test
  used on   S08, S16

AutostartCard (Settings -> Automation)
  states    loading skeleton, off ("Off: Qwark only opens when you start it yourself."), on
            ("On: Qwark opens when you sign in to Windows."), busy (switch disabled), unsupported
            (switch disabled + honest note), read error (note + retry by flipping again); shows
            the registered exe path as a secondary hint line
  a11y      native button role="switch" with aria-checked, aria-labelledby + aria-describedby
  used on   S11, S16
```

## Integration card

```
IntegrationCard
  GitHub: token password field + default repo (owner/name) + Save token / Test / Remove buttons,
          pill "Connected as @login" or "Token saved" or "Not connected".
  Mail:   provider/email/app-password fields rendered as an honest unavailable bridge note in this
          build (inputs disabled, explanation text), never pretends to test a connection.
  a11y    labels on every field, status live regions, disabled controls have explanatory text.
  used on   S10
```

## Sidebar item

```
NavItem
  states    default (text-muted, transparent), hover (surface-muted, text), active (accent-soft,
            accent, 3px accent bar left, font 650), focus-visible
  tokens    radius sm, height 40px, icon 18px line icon (own SVG set)
  used on   S05–S14
```

## Drawer (History)

```
HistoryDrawer
  layout    covers the panel body below the header, slides from right 260ms ease; mobile covers
            full panel; header "History" + count + close; rows show title (2-line clamp), relative
            timestamp, delete icon; footer hint "Stored on this computer only".
  states    closed, open, loading (3 skeleton rows), empty (small mascot + message + "Start a chat"
            button), filled, deleting (row busy), error toast.
  a11y      role="dialog" aria-modal="true" within panel, focus moves to heading, Escape closes
            drawer first (not whole panel), confirm modal for delete, focus restored.
  used on   S03, S04
```

## Toast / notification banner

```
Toast
  variants  info, success, error, notification (due timer/alarm/reminder, warning-bg + bell)
  placement bottom-center on stage (desktop), top-safe on mobile; toast stack max 3; auto-dismiss
           info 3.5s, success 3.5s, error 6s, notification 15s with dismiss + "View" optional.
  states    entering (translateY + fade 180ms), visible, leaving
  a11y      container role="region" aria-label="Notifications"; info/success role="status",
            error role="alert"; notification has explicit Dismiss button; chime respects mute.
  used on   all screens
```

## Modal confirm

```
ConfirmDialog
  layout    small centered card 360px, icon + title + body + Cancel / Confirm buttons; focus trap.
  states    default, busy (confirm button spinner, both disabled), error (kept open, message shown)
  a11y      role="alertdialog" aria-modal="true", initial focus on Cancel, Escape cancels, visible
            title/description ids.
  used on   S04 (delete chat), S12 (clear history, delete memory already immediate with undo toast)
```

## Skeleton

```
Skeleton
  variants  text-line, bubble, row, card
  states    shimmer under normal motion; static neutral block under power save / reduced motion
  tokens    surface-muted base, color-mix with surface for highlight, radius sm
  a11y      wrapped in aria-hidden="true", parent has aria-busy="true" and a visually hidden
            "Loading…" status
  used on   S03 (history), S04 (list), S11 (schedules), S12 (memories)
```

## Status pill

```
Pill
  variants  neutral (surface-muted/text-muted), ok (color-mix success 14% / success),
            error (danger-bg/danger), warning (warning-bg/warning), accent (accent-soft/accent)
  states    static, with dot, with spinner
  tokens    radius pill, font xs/650, padding 4/10
  a11y      text is always present (never colour-only), decorative dot aria-hidden.
  used on   S08, S10, S13, S15
```

## Onboarding card

```
Onboarding
  layout    full-viewport stage with ambient waves; centered two-column composition at ≥960px
            (brand/mascot story left, step card right 468px); single column stacked ≤900px.
            Step 1: mode cards (Local & private / My own keys). Step 2: 16-language scrollable grid with English preselected +
            optional name. Step 3: address style radios + custom text. Progress "Step n of 3"
            + accessible progress bar; Back / Next / Get started.
  states    default, selected, validation error (custom address requires text; name trimmed),
            submitting (button busy, disabled), backend error banner with Retry.
  a11y      one <h1>, fieldsets/legends for radio groups, focus moves to step heading on change,
            Enter submits step, Escape does not dismiss first-run.
  used on   S01
```

## Corner stage and panel

```
CornerStage
  desktop   full-viewport ambient background; top-left brand plate (spark mark, "Qwark", short
            "Ctrl+Alt+Q to wake" hint), bottom-left a whisper caption ("Local by default. Your data
            stays on this computer."). Mascot button rests bottom-right above a hairline shelf.
            Panel: 432px wide, max-height 640px, anchored bottom-right 24px, radius lg, shadow
            panel, transform-origin bottom right; opens with 380ms ease/spring scale+fade; tail
            triangle/caret points to mascot. Closed stage shows mascot only + subtle hover label.
            ≤640px: panel becomes full-screen sheet (inset 0, radius 0) with mascot hidden while open.
  header    brand spark 30px in accent-soft tile, title "Qwark", state line ("Here when you need
            me" / "Listening…" / "Thinking…" / "Speaking…"), 4 icon buttons: New chat, History,
            Settings, Collapse (arrow down) each 36px with tooltip via aria-label + title.
  body      message scroll area; empty state (mini mascot, h2, one-line hint, 3 quick chips);
            loading skeletons while history loads; error banner if chat request fails before
            stream starts ("Couldn't reach Qwark. Retry").
  composer  textarea (auto-grow, placeholder, Enter send, Shift+Enter newline) + icon mic button
            + accent Send button; during streaming send becomes Stop; char limit 4000 with
            counter near limit; disabled send when empty/streaming except stop; mic shows accent
            pulsing ring while listening; captions via aria-describedby for shortcuts.
  states    closed, opening, open empty, loading, filled, thinking, streaming, speaking, stopped,
            error bubble, offline, history drawer open, collapse timer pending.
  a11y      panel role="region" aria-label "Conversation with Qwark"; mascot button aria-expanded;
            hotkey Ctrl+Alt+Q toggles; Escape closes drawer/modal first then panel; collapse timer
            never fires while input has text or state != idle; focus moves to composer on open
            (unless opened from settings history) and returns to mascot on collapse.
  used on   S02, S03, S04, S15
```

## Design check page

```
DesignPage (#/design)
  purpose   isolated proof of tokens and primitives before/after screens: palette swatches, type
            specimen, buttons in every variant/state, fields, toggles, sliders, pills, bubbles,
            drawer sample, mascot in all states, both themes via toggle. Hidden from main nav.
  used on   S15
```

## RustonOS theme layer (pass 3)

The interface follows the RustonOS visual language: plum glass surfaces, a warm
peach-to-orange accent, Inter/Segoe UI Variable type and 21px windows. Tokens in
`tokens.json`:

| role | dark | light |
| --- | --- | --- |
| bg / surface / surface-raised | `#211F2B` / `#1B1826` / `#262233` | `#F4EAE3` / `#FFFAF5` / `#FFFDFB` |
| surface-muted / accent-soft | `#292534` / `#3E2C31` | `#F0E4DC` / `#FFE3D1` |
| text / text-muted | `#FDF8F4` / `#C5C1CB` | `#302637` / `#665E6B` |
| accent / accent-hover / on-accent | `#FFA476` / `#FFB991` / `#2B1A10` | `#AD420D` / `#94380A` / `#FFFFFF` |
| success / warning / danger | `#5FE3A1` / `#FFCF70` / `#FF8F8F` | `#1A7A4C` / `#8A5600` / `#B3261E` |
| radius xs/sm/md/lg/xl | 8 / 12 / 16 / 21 / 24 | same |
| mascot body-b → body-a | `#FFC38F` → `#FF6A2F` | `#FFC38F` → `#FF7A3D` |

Components restyled in the appended "RustonOS theme layer" of `app.css`:

```
BrandMark     36px tile, orange accent gradient, dark/white on-accent spark glyph, warm glow shadow
Button        primary: gradient accent-hover→accent, glow, inset top highlight; secondary: raised glass
              with strong border, accent tint on hover; ghost: text-colour tint on hover
Input/Select  surface-muted mixed translucent fill, strong border, accent border + 3px peach ring on focus
Switch        border-strong track, accent fill when on
Card          translucent card colour + subtle top highlight, 16px radius, soft shadow
Chip          (suggestions) raised glass box, 16px radius, accent spark icon, accent border/tint on hover
Bubble        user: accent gradient, tight 4px bottom-right corner; assistant: raised glass, tight
              bottom-left corner; error/stopped keep their semantic backgrounds
Toast/Modal   glass surface, glass border, 16px radius, window shadow; semantic tints for error/notification
Settings      window gradient (tinted surface → surface → accent tint), glass sidebar/topbar, nav active
              pill = accent 16% tint + accent text (no left bar), 21px window radius
```

## Desktop tray-flyout components (native exe only, `html.is-desktop`)

```
TrayIcon      the Qwark logo: a chat bubble with a spark cut out, on a cream
              glass tile (icons/32x32.png for the tray, 16-256 px PNGs +
              icon.ico for the exe/Explorer/Alt+Tab/window icon; generated by
              make_icons.py from pure vector geometry);
              at rest the tray icon IS the app and the window is hidden. The app
              writes IsPromoted = 1 to its own HKCU NotifyIconSettings entry so the
              icon shows on the Windows 11 taskbar (not only in the overflow).
PanelFlyout   hidden window -> qwark_set_mode("panel") -> 440x668 frameless transparent
              always-on-top window, bottom edge 6px above the taskbar, horizontally
              centred on the tray icon and clamped to the work area. The .panel card
              fills the window edge to edge (left/right/top 0, bottom 14px kept for
              the tail), radius 21px, 1px glass border, box-shadow: none, and a 14px
              rotated tail at left: calc(var(--tail-x) - 7px) pointing at the icon.
              While open it is listed on the taskbar and in Alt+Tab (AddTab); hiding
              it removes it again (DeleteTab).
              Breakpoints: anchored rect from Shell_NotifyIconGetRect (icon or
              overflow chevron) -> bottom-right work-area fallback with tail at right.
              Motion: panelFlyoutIn 200ms cubic-bezier(0.23, 1, 0.32, 1), opacity 0
              -> 1, translateY(10px) -> 0, scale(0.96) -> 1, transform-origin at the
              tail tip; runs only for pointer-driven opens after --tail-x is known,
              never for Ctrl+Alt+Q and never on re-renders. Reduced motion: none.
NoticeBubble  qwark_set_mode("notice") -> 420x116 flyout above the tray icon; the
              notification toast fills the window (8px side/top, 22px bottom, no
              outer shadow) and carries a 12px tail at left: calc(var(--tail-x) -
              14px); never takes focus and is never on the taskbar / Alt+Tab; hides
              on dismiss/timeout.
DeskTitleBar  46px drag region (data-tauri-drag-region) with 28px brand tile, "Qwark",
              separator, subtitle (Welcome / Settings / Знакомство / Настройки),
              34x28 minimise and close buttons; close turns danger-coloured on hover.
              Shown in onboarding + settings; replaces the browser sidebar brand and
              topbar close button.
WinButtons    minimise -> qwark_minimize; close in settings -> closeSettings() -> hidden;
              close in onboarding and About -> quitApp() -> qwark_quit.
NativeChrome  DWM frame stripped at startup (DWMWA_WINDOW_CORNER_PREFERENCE =
              DWMWCP_DONOTROUND, DWMWA_BORDER_COLOR = COLOR_NONE). Desktop surfaces
              (panel, notice, onboarding stage, settings window, design page, boot
              error) fill the window and paint no outer box-shadow, so nothing is
              clipped into a purple/grey frame. The 640px phone breakpoint is scoped
              to html:not(.is-desktop), so the 440px flyout keeps its tail, 21px inner
              radii and regular paddings. Panel toasts sit at top: 70px, below the
              header. StatusDot (7px, 3px ring) is nudged 1px down (position: relative;
              top: 1px) to sit optically centred on the lowercase status label, and
              the truncation (white-space/overflow/text-overflow) lives on
              .panel-status-text, not on the .panel-status flex row, so the ring is
              never clipped flat on the left. Programmatic-only focus targets
              ([tabindex="-1"]: panel region, headings, drawer, settings content)
              never draw the accent focus ring; opening the flyout focuses the
              composer. Exe icon: build.rs watches icons/icon.ico so tauri-build
              re-embeds the peach-spark .ico resource on every rebuild.
```

Logo / `brandMark(size)` (pass 5.4):

- Mark: a chat bubble with a symmetric four-point spark cut out of it, on a
  cream glass tile. viewBox 64: tile rounded rect `rx 14.4` (22.5%) filled with
  the vertical cream gradient `#FFFAF4 → #FFECDE (55%) → #FFD6C4` plus a faint
  radial sunset haze (`#FF5A78` 20% → `#FF9A58` 10% → transparent, centre
  `0.5, 0.56`, r `0.62`). Bubble: rounded rect `6.4, 7.04 51.2×46.08 rx 15.04`
  plus tail triangle `(18.24,49.28) (28.16,51.2) (11.2,60.8)`. Spark cut:
  centre `(32, 29.76)`, R `15.04`, concave quadratic arcs with control radius
  `0.18 R` — tips `(32,14.72) (47.04,29.76) (32,44.8) (16.96,29.76)`, controls
  at `(±1.914, ±1.914)` around the centre; path
  `M32 14.72Q33.914 27.846 47.04 29.76Q33.914 31.674 32 44.8Q30.086 31.674
  16.96 29.76Q30.086 27.846 32 14.72Z`. Fill: bubble gradient stretched over
  its bounding box `#FF4694 → #FF607C (30%) → #FF8064 (56%) → #FFA670 (80%) →
  #FFD090`, top gloss 24% → 0, plum drop shadow `#70304E` (offset down 1.54,
  opacity 59%, blur 1.28), warm hairline rim `#784652` 18% at 0.512 stroke.
  In the SVG the bubble is a `<mask>` (white bubble+tail, black spark); the
  shadow is a nested masked+blurred group so the blur spreads outside.
- Raster twin in `replica/scripts/make_icons.py` (Pillow, 1024 master): same
  geometry in fractions of the tile (bubble 0.10–0.90 × 0.11–0.83, r 0.235,
  tail, spark at 0.50/0.465 R 0.235 inner 0.18 — 1.10× larger cut for 16–32 px),
  haze 16%, gradient normalised over the bubble bbox (`(u·0.55+v·0.85)/1.4`
  remapped 0.06–0.94), gloss `((1−y/0.9bh)^1.8·0.24)`, shadow blur 0.020 /
  offset 0.024 / alpha 150, rim `#784652` alpha 46.
- Sizes: `brandMark('sm')` 34px in the panel header, 28px in the desktop
  titlebar (`.desk-title-id .brand-mark--sm`), `'md'` 38px (landing, sidebar,
  design page), `'lg'` 46px. `.brand-mark` is a transparent inline-grid wrapper
  with a soft plum `filter: drop-shadow(0 4px 8px rgba(112,48,78,.26))` (theme
  block 0 5px 10px `.28`; titlebar 0 2px 5px `.24`); the SVG (`.brand-logo`)
  fills it. Mask/gradient ids are suffixed per instance. No font dependency.
- Twins: `web/assets/favicon.svg` (`/assets/favicon.svg`), `icons/icon.ico`
  embedded in `Qwark.exe` (Explorer, taskbar, Alt+Tab, `WM_GETICON`), tray
  `icons/32x32.png` via `include_bytes!`, and `icons/icon.png` 1024 master.
- History: the 12 letter/silhouette explorations and the 8 silhouette drafts are
  kept in `replica/logo-variants/` (generators `replica/scripts/logo_variants.py`
  and `logo_silhouettes.py`).
- Theme note: the UI ships two themes — dark (plum canvas `#211F2B`, glass
  surfaces) and light (cream `#F4EAE3` / `#FFFAF5`, deep plum text, burnt-orange
  accent) — chosen in Settings → Appearance (Theme: System / Light / Dark, plus
  Interface language, Text size Small/Regular/Large, Power saving and Hide the
  panel to the taskbar). The logo keeps its own cream/sunset colours in both
  themes.

Message actions (pass 5.2):

- User bubble: `Copy` (`data-action="copy-message"`, label `chat.copyMessage`) and
  `Edit` (`data-action="edit-message"`, label `chat.edit`, pencil icon), 11px
  underline-free text buttons in `.msg-actions` under the bubble, same style as
  the assistant's Replay/Copy row. Edit is omitted while a reply is streaming and
  for temp bubbles that have no server id yet.
- Editing state: the edited bubble gets `.is-editing` (accent 2px outer ring),
  the composer shows `.composer-editing` above the form ("Editing message" +
  Cancel), the send button keeps the arrow icon with label `chat.editSend`
  ("Save and send") and `.is-edit-send`. The composer is prefilled with the
  message text; Esc or Cancel restore the draft that was in the composer before
  editing started. Sending truncates that message and every later one locally and
  on the server (`edit_message_id` / `editMessageId` →
  `db.truncate_from_user_message`) and streams a fresh reply.
- `.composer-dock` wraps the editing bar and the form and owns the top border;
  `.composer` stays the padded flex row (mic, textarea, send).

Window modes (set by `qwark_set_mode` from `syncWindowMode()`):

| mode | size (logical) | position | taskbar / Alt+Tab | surface |
| --- | --- | --- | --- | --- |
| corner | — | window hidden | removed | resting state: tray icon only |
| notice | 420×116 | above the tray icon, 6px above the taskbar | excluded | notification bubble with tail |
| panel | 440×668 (card 440×654 + 14px tail strip) | above the tray icon, 6px above the taskbar | listed while open | chat panel with tail |
| settings | 1108×724 | centred on the work area | listed while open | desktop title bar + sidebar + content (or design page) |
| onboarding | 1024×716 | centred on the work area | listed while open | desktop title bar + welcome story/card (language preselected from Windows) |

Screenshots: `replica/clone-screens/S16-native-onboarding.png`, `S16-native-alt-tab.png`
(Windows Alt+Tab switcher during onboarding), `S16-native-tray.png` (taskbar crop with
the promoted icon), `S16-native-panel.png`, `S16-native-alt-tab-settings.png` (Alt+Tab
during Settings), `S16-native-models.png`, `S16-native-autostart.png`,
`S16-native-notice.png`, `S16-native-auto-language-ru.png`, plus `S01-auto-ru.png` and
`S03-chat-edit.png` (user-bubble Copy/Edit actions and the editing bar) from the
browser harness.
