// A scripted stand-in for Ollama's /api/chat, so e2e turns run without a
// model. A user question about the weather gets a call to the demo MCP
// server's get-forecast tool; the tool's result gets a one-line answer. A
// message containing "events surface" calls the real render-surface tool with
// a surface whose Button opens an external link. A message containing "sum of
// squares" calls run-code, and the answer repeats what the tool returned. One
// containing "compare the forecasts" calls run-code with a script that calls
// the demo tool twice and then bash, which needs approval. Any
// other request (such as the conversation title) gets a short title. A message
// containing "hold this turn" gets no answer for a minute, so a client can
// cancel the turn while it runs.
//
// Usage: node mock-ollama.mjs <port>

import { createServer } from "node:http";

const port = Number(process.argv[2] ?? 18788);
const FORECAST_TOOL = "mcp__demo__get-forecast";
const SURFACE_TOOL = "render-surface";
const CODE_TOOL = "run-code";
const CODE = /sum of squares/i;
const COMPARE = /compare the forecasts/i;
// Prints neither summary the forecasts return.
const COMPARE_CODE = `import asyncio

berlin, london = await asyncio.gather(
    tools.mcp__demo__get_forecast(city="Berlin"),
    tools.mcp__demo__get_forecast(city="London"),
)
warmest = max(berlin, london, key=lambda day: day["temperature"])
print("warmest:", warmest["city"])
try:
    note = await tools.bash(command="echo noted")
    print(note.strip())
except ToolDenied as reason:
    print("not run:", reason)
`;
const HOLD = /hold this turn/i;
const SURFACE = /events surface/i;
const HOLD_MS = 60_000;

// A real surface draft: a title, a line of text, and a Button whose `openUrl`
// points outside the org's (empty) link allowlist, so the client asks first.
const SURFACE_DRAFT = {
  title: "Weekend in Berlin",
  fallback_text:
    "Three events in Berlin this weekend. Open https://example.org/berlin/events for details.",
  components: [
    { id: "root", component: "Column", children: ["title", "blurb", "cta"] },
    { id: "title", component: "Text", text: "Events in Berlin" },
    {
      id: "blurb",
      component: "Text",
      text: "Three picks for this weekend, starting with a concert at silent green.",
    },
    {
      id: "cta",
      component: "Button",
      child: "cta_label",
      variant: "primary",
      action: {
        functionCall: {
          "@call": "openUrl",
          args: { url: "https://example.org/berlin/events" },
        },
      },
    },
    { id: "cta_label", component: "Text", text: "Open details" },
  ],
  data_model: {},
};

function reply(body) {
  const messages = body.messages ?? [];
  const last = messages[messages.length - 1] ?? {};
  const tools = (body.tools ?? []).map((tool) => tool.function?.name);
  if (last.role === "tool" && last.name === SURFACE_TOOL) {
    return {
      role: "assistant",
      content: "Here are the events for this weekend.",
    };
  }
  if (last.role === "tool" && last.name === CODE_TOOL) {
    // Only the sandbox knows the number: it is nowhere in the request.
    return {
      role: "assistant",
      content: `The sandbox returned:\n${last.content}`,
    };
  }
  if (last.role === "tool") {
    return { role: "assistant", content: "It is sunny and 21°C in Berlin." };
  }
  if (tools.includes(SURFACE_TOOL) && SURFACE.test(last.content ?? "")) {
    return {
      role: "assistant",
      content: "",
      tool_calls: [
        { function: { name: SURFACE_TOOL, arguments: SURFACE_DRAFT } },
      ],
    };
  }
  const asked = last.content ?? "";
  if (tools.includes(CODE_TOOL) && (CODE.test(asked) || COMPARE.test(asked))) {
    const code = CODE.test(asked)
      ? "result = sum(i * i for i in range(1, 101))"
      : COMPARE_CODE;
    return {
      role: "assistant",
      content: "",
      tool_calls: [{ function: { name: CODE_TOOL, arguments: { code } } }],
    };
  }
  if (tools.includes(FORECAST_TOOL) && /weather/i.test(last.content ?? "")) {
    return {
      role: "assistant",
      content: "",
      tool_calls: [
        { function: { name: FORECAST_TOOL, arguments: { city: "Berlin" } } },
      ],
    };
  }
  if (/thanks/i.test(last.content ?? "")) {
    return { role: "assistant", content: "You're welcome." };
  }
  return { role: "assistant", content: "Weather in Berlin" };
}

createServer((req, res) => {
  let raw = "";
  req.on("data", (chunk) => (raw += chunk));
  req.on("end", () => {
    if (req.url === "/api/chat" && req.method === "POST") {
      const body = JSON.parse(raw || "{}");
      const last = (body.messages ?? []).at(-1) ?? {};
      if (HOLD.test(last.content ?? "")) {
        setTimeout(() => res.writeHead(503).end(), HOLD_MS);
        return;
      }
      const chunk = {
        model: body.model,
        message: reply(body),
        done: true,
        done_reason: "stop",
        prompt_eval_count: 1,
        eval_count: 1,
      };
      res.writeHead(200, {
        "content-type": body.stream
          ? "application/x-ndjson"
          : "application/json",
      });
      res.end(JSON.stringify(chunk) + "\n");
    } else if (req.url === "/api/embed" && req.method === "POST") {
      const body = JSON.parse(raw || "{}");
      const inputs = [body.input ?? ""].flat();
      res.writeHead(200, { "content-type": "application/json" });
      res.end(
        JSON.stringify({ embeddings: inputs.map(() => Array(768).fill(0)) }),
      );
    } else if (req.url === "/api/tags") {
      res.writeHead(200, { "content-type": "application/json" });
      res.end(JSON.stringify({ models: [{ name: "mock" }] }));
    } else {
      res.writeHead(404).end();
    }
  });
}).listen(port, "127.0.0.1");
