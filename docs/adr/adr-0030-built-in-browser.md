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

The client covers the few commands the tool needs, so it uses no DevTools library.

### Sessions

Each conversation has its own browser process with an empty profile, deleted afterwards. Conversations, spaces and organizations therefore share no cookies or logins. A Subagent Process has a conversation of its own, and so a browser of its own. That browser closes when the run ends, however it ends, because nobody can continue the conversation.

When all browsers are in use, the one unused for longest is closed, if it has been unused for a tenth of the idle timeout.

### What the model sees

The page is an outline of its accessibility tree. Elements the model can act on carry a `ref`. Refs are valid until the next snapshot or page load.

`click` and `type` also take the element's name, and fail if it does not match the ref. An approval request therefore shows the element as the page labels it, not as the model describes it. They also fail if the page renamed the element after the snapshot.

A page cannot change what the tool reports about it: the URL and title come from the browser, and helper scripts run in an isolated world. Outlines, notices and DevTools messages have a size limit.

Operations stop at the first failure, unlike those of other tools. The later ones were planned for a page that is not there.

### Permissions

Actions that only look at the open page, or leave it, are allowed by default: `snapshot`, `scroll`, `screenshot`, `back` and `close`. The others follow the normal path, so they ask, or are denied on a turn that cannot prompt. `open` matches rules on its URL, as `web-fetch` does.

### Private networks

Rules see only the URLs the model opens. Links, redirects and scripts lead elsewhere. A page could use them to reach a router or an internal service, and show the model the answer.

Every connection of the browser therefore goes through a SOCKS proxy inside the server, whatever started it: page, frame, script, image or WebSocket. The proxy resolves the host, refuses private addresses, and connects to the addresses it checked. A server that changes its DNS answer cannot get past it.

One private host and port is exempt: the one the model opened last, if it was private at that time, and only at the addresses it had then. The page before is unloaded first, so it cannot use the exemption. The exemption and its connections end when the tab shows another site.

## Alternatives

- **An external MCP server for browsing** works today through `[mcp]`. It needs Node.js, and one browser would serve every space.
- **A full DevTools client crate** brings generated bindings for the whole protocol.
- **Control of the user's own browser** through an extension keeps their logins. It is a separate feature with a different risk.

## Consequences

- The tool's definition is sent with each model request where a browser is installed.
- Most containers do not allow the browser's own sandbox, so it does not start there. The server never turns that sandbox off. An operator can, with a wrapper script as `executable`.
- A public page that embeds a service on a private network loses that part. A private site that spans several hosts or ports works only in part.
- The browser does not use the proxy settings of the machine.
- The model cannot see screenshots. They go to the user.
- Content inside frames is not part of the outline.
