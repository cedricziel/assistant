## Adaptive Navigation Shell

### Summary

The navigation shell (`NavShell`) becomes platform-aware, rendering Cupertino navigation on Apple touch platforms and Material navigation on web/macOS.

### Requirements

- **REQ-1**: On Apple touch platforms, compact width (< 768dp): render `CupertinoTabBar` at the bottom with the 4 primary destinations + a "More" item.
- **REQ-2**: On Apple touch platforms, regular width (>= 768dp): render a sidebar with all destinations (primary + overflow) using a styled `ListView`. The sidebar should visually match Apple's iPad sidebar pattern (translucent background, selected state highlight, SF Symbols icons via `cupertino_icons`).
- **REQ-3**: Compact Material layouts use a conversation drawer with a user menu and no bottom tabs. Wide layouts show conversations directly in the sidebar across pages. The user menu at the bottom contains the other destinations and space switching when available.
- **REQ-4**: More opens a scrollable Cupertino page. Cancel returns to the previous screen. At large text sizes, tabs keep accessible names and use icons when labels no longer fit.
- **REQ-5**: The 768dp breakpoint is shared across all platforms (no platform-specific breakpoints).
- **REQ-6**: Active destination highlighting must work correctly for both primary and overflow routes on all platform variants.

### Acceptance Criteria

- iPhone Simulator shows CupertinoTabBar with 5 items (4 primary + More).
- iPad Simulator (landscape) shows sidebar list, no bottom tab bar.
- On web, collapsing the sidebar moves history into a drawer accessible from the chat header.
- Tapping "More" on iPhone shows a Cupertino page of secondary destinations.
- Route-based active state highlighting works on all variants.
