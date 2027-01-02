# Assistant design system

The conversation is the main surface. Keep controls near the content they
affect. Use one prominent heading in an empty chat. Once messages arrive,
give that space back to the thread.

## Color and depth

Read colors from the active [theme](lib/shared/theme/assistant_theme.dart).
Use the same roles for both brightness settings.

| Role | Light | Dark | Use |
| --- | --- | --- | --- |
| `surface` | #FFFFFF | #19191A | Chat canvas and header |
| `surfaceContainerLow` | #F7F7F8 | #141415 | Sidebar and drawer |
| `surfaceContainerLowest` | #FFFFFF | #242425 | Composer, search and menus |
| `onSurface` | #1A1A1D | #F4F4F5 | Headings, names and messages |
| `onSurfaceVariant` | #64646C | #B5B5BB | Secondary text and icons |
| `outlineVariant` | #DEDEE1 | #404043 | Fine borders and separators |
| `secondaryContainer` | #E9E9EB | #303032 | Selected conversation |
| `onSecondaryContainer` | #19191B | #FAFAFA | Selected conversation text |
| `primary` | #242426 | #EEEEEF | Send, user messages and initials |
| `onPrimary` | #FFFFFF | #202022 | Text and icons on primary fills |

Keep the canvas flat. Separate the sidebar with a fine vertical rule. Give
the composer a soft shadow and a thin border so the writing area stays
distinct on white. Menus float above the page. Use a visible focus outline,
quiet hover fills and persistent selection. Reserve status colors for meaning.

## Type

Use the bundled [Geist Sans](assets/fonts/geist/OFL.txt) variable font for UI
text and JetBrains Mono for code. Use the [type scale](lib/shared/theme/assistant_typography.dart)
through the active text theme. Sizes are logical pixels before accessibility scaling.

| Role | Size | Weight | Tracking | Use |
| --- | ---: | ---: | ---: | --- |
| headlineMedium | 30 | 500 | −1 | Empty chat |
| headlineSmall | 24 | 500 | −0.7 | Empty chat below 480 px |
| titleMedium | 15 | 600 | −0.25 | Section title |
| bodyLarge | 15 | 400 | −0.1 | Composer input |
| bodyMedium | 14 | 400 | −0.1 | Reading text |
| labelLarge | 13 | 500 | −0.1 | Menu actions and Persona |
| bodySmall | 12 | 400 | 0 | Supporting text |

The sidebar uses a 14 px heading, 13 px regular conversation names and
11 px timestamps. Use 40 px rows on desktop and 48 px in the phone drawer.
Keep names on one line with an ellipsis. Allow the welcome
heading to wrap. Use sentence case for labels.

## Layout and interaction

Use the [spacing and layout values](lib/shared/theme/assistant_spacing.dart).
The spacing steps are 4, 8, 12, 16, 24 and 32 px. Keep 8 px corners on search
and selected rows, 12 px on menus and 18 px on the writing surface.

- At 768 px and wider, show one 280 px sidebar that can collapse to 72 px.
  Below 768 px, open the same list and account menu in a drawer. Native
  Apple touch layouts retain their own navigation.
- Keep search above the conversation list. Dock Archived above the account
  menu on desktop and scroll its expanded contents independently. Place the signed-in name and
  initials at the bottom. Put space switching, Skills, Automations and
  settings in that menu. Hide space switching for a sole default space.
- Show the conversation title on one line in the header. Leave it blank
  for an untitled chat. Keep the Persona name in the composer.
- Keep the pencil at the right of the chat header with a New Chat tooltip.
  On other pages, place it beside Conversations.
- Center the empty composer under the heading with a 24 px gap. Cap it at
  736 px. Show starter prompts below it. In an active chat, anchor the
  composer at the bottom and cap it at 840 px. Center the thread in the same
  column. Align replies with the left edge and user messages with the right.
- Put the input above the action row. Keep attachment on the left and
  Persona, voice when available, and send on the right. Show a plain name
  for one Persona, a picker for several and no control for zero.
- Keep the send arrow legible while disabled. Enable it for text or an
  attachment. Replace it with Stop during a response.

## Secondary screens

Center list content, search and compact page headers in the same 840 px
column. Keep forms within 640 px. Allow instructions and errors to wrap,
and keep the main submit action reachable with the keyboard open.
Use a pinned toolbar on the web and a collapsing title on iPhone and iPad.
Give creation actions a name for assistive technology. For empty lists,
offer the next action beside the explanation. Keep filtered results distinct
from an empty collection.

## Checking changes

Update shared theme roles and this guide together. Check the web preview at
320×568, 568×320, 767×1024, 768×1024 and 1440×900. Check empty and active
chats, a long name, the drawer, keyboard focus and the account menu.
Run the [theme tests](test/unit/shared/theme/) and
[chat layout tests](test/widget/features/chat/chat_screen_layout_test.dart).
