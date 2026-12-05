---
version: 1
slug: "docs-design-prototype-index-html"
primary_target: "docs/design/prototype/index.html"
related_targets: []
---

# Surface brief: Papercast prototype (docs/design/prototype/index.html)

Mode: Operate. Scope: macOS desktop app screens D0-D13 + iPhone M1-M7 as one clickable HTML file (fake data).

## Direction contract

THESIS: A quiet working tool opened once or twice a day to tidy a queue and unblock things. The one idea: every paper is a short "line" of four stops (PDF, review, script, audio) so the whole queue reads as "which stop has each paper reached". Refuses: glass cards, purple gradients, hero metrics, card grids of identical icon+heading+text, decorative motion.

OWN-WORLD: The user chose to compare TWO looks in the same file, switchable at runtime (`data-theme` on <html>):
- `mac` (plain): neutral macOS-app look. Light grey sidebar/rail, white content, hairline borders, system blue accent, 6-8px radii, small 12-13px UI text. Stage dots are small circles in a row.
- `line` (Seoul subway line map): same layout and controls, but tinted blue-white ground (#f3f6fb-ish), bolder 600-700 gothic labels, round numbered queue badges, and stage dots drawn as STOPS ON A LINE: a 3px line joins four stops; passed stops filled in the state colour, current stop a ring that turns (still when reduced motion), blocked stop shows a small hourglass or X glyph with a dashed segment after it.
Both themes: state colours running blue, done green, waiting amber, failed red, off grey; colour is never the only signal (icon + short text always). System font stack only (-apple-system, "Apple SD Gothic Neo", sans-serif); mono only for code and numbers. Tabular numerals. Fixed rem type scale 12/13/14/16/20/24. No external fonts, images, CDNs.

STORY: Open the app, see within a second whether the Mac is working or stuck and why; fix a stuck item in one or two clicks; pick a paper from recommendations; go.

SIGNATURE MOVE: the stage-dot component (`stageDots(item)`) used identically in the queue, item detail, menu bar and iPhone. Everything else stays standard.

FORM: Standard macOS patterns: top bar, left rail, content area, right sidebar, bottom mini player, popover, sheet dialog, tabs, segmented controls. Controls are native-looking HTML (button, input, select, dialog).

REFERENCE: docs/design/ia.md section 2 for the layout; docs/design/screens.md for every element and state.
