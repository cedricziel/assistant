# ADR 0030: The Built-in Browser Is an Installed Chromium Over a Pipe

**Status**: Accepted
**Date**: 2027-01-02
**Builds on**: [ADR-0023](adr-0023-tool-permission-decision-model.md), [ADR-0027](adr-0027-tools-take-operations.md)

## Context

`web-fetch` returns the HTML a server sends. It cannot read pages that JavaScript builds, and it cannot click or fill in a form.

## Decision

**A `browser` tool drives an installed Chrome, Chromium or Edge, headless, over the DevTools protocol.** `crates/browser` holds the protocol client and the sessions. The tool is offered only when a browser is found.

### Transport

The server talks to the browser over a pair of pipes, not a debugging port. No other local process can connect, and the browser exits when the server does, even after a crash. Windows cannot pass the pipes this way, so the tool is not offered there.

The client covers the few commands the tool needs and adds no dependency.

### Sessions

Each conversation has its own browser process with an empty profile, deleted afterwards. Conversations, spaces and organizations therefore share no cookies or logins. A Subagent Process has a conversation of its own, and so a browser of its own.

### What the model sees

The page is an outline of its accessibility tree. Elements the model can act on carry a `ref`. Refs are valid until the next snapshot or page load.

`click` and `type` also take the element's name, and fail if it does not match the ref. An approval request therefore shows the element as the page labels it, not as the model describes it.

Operations stop at the first failure, unlike those of other tools. The later ones were planned for a page that is not there.

### Permissions

Actions that only look at the open page, or leave it, are allowed by default: `snapshot`, `scroll`, `screenshot`, `back` and `close`. The others follow the normal path, so they ask, or are denied on a turn that cannot prompt. `open` matches rules on its URL, as `web-fetch` does.

Rules see only the URLs the model opens. Links, redirects and scripts lead elsewhere, so the browser refuses to load a page from a private network address unless the model opened that origin itself.

## Alternatives

- **An external MCP server for browsing** works today through `[mcp]`. It needs Node.js, and one browser would serve every space.
- **A full DevTools client crate** brings generated bindings for the whole protocol.
- **Control of the user's own browser** through an extension keeps their logins. It is a separate feature with a different risk.

## Consequences

- The tool's definition is sent with each model request where a browser is installed.
- Most containers do not allow the browser's own sandbox, so it does not start there. The server never turns that sandbox off. An operator can, with a wrapper script as `executable`.
- The address check looks up the host before the browser does. A server that changes its DNS answer in between can get past it. Scripts, images and frames are not checked; the model does not see their content.
- The model cannot see screenshots. They go to the user.
- Content inside frames is not part of the outline.
