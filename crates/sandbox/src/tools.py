# The script's `tools`. This text is fixed: tool names, arguments and results
# reach it as data at run time and are never part of it.
def _bind_tools():
    # Held here, so a script that reuses the name keeps its tools.
    call_host = invoke

    class ToolError(Exception):
        """A tool failed, or could not be called."""

    class ToolDenied(Exception):
        """The call was not permitted, so the tool did not run."""

    class Tools:
        __slots__ = ()

        def __getattr__(self, name):
            if name.startswith("__") and name.endswith("__"):
                raise AttributeError(name)

            async def call(**params):
                reply = await call_host(name, **params)
                if "ok" in reply:
                    return reply["ok"]
                if "denied" in reply:
                    raise ToolDenied(reply["denied"])
                raise ToolError(reply["error"])

            return call

    ToolError.__qualname__ = "ToolError"
    ToolDenied.__qualname__ = "ToolDenied"
    return Tools(), ToolError, ToolDenied


tools, ToolError, ToolDenied = _bind_tools()
del _bind_tools
