/* How a view hears from the AI app that shows it, by the MCP Apps protocol:
   JSON-RPC 2.0 messages with the frame's parent. The view asks to start with
   ui/initialize, says it is ready with ui/notifications/initialized, and draws
   each ui/notifications/tool-result. It sends nothing else but its height and
   the replies the protocol needs. It calls no tool and reaches nothing
   outside.

   ChatGPT speaks the same protocol. It also keeps an older way, the result in
   window.openai.toolOutput and an openai:set_globals event when it changes,
   which the view reads too if it is there. */
(function () {
  var parent = window.parent;
  var started = null;
  var shown = null;

  function send(message) {
    message.jsonrpc = "2.0";
    parent.postMessage(message, "*");
  }

  /* The page's own height, so the app can fit the frame to it. */
  function size() {
    var height = Math.ceil(document.body.getBoundingClientRect().height);
    send({ method: "ui/notifications/size-changed", params: { height: height } });
  }

  function show(result) {
    shown = result;
    draw(result);
    size();
  }

  function theme(context) {
    if (context && (context.theme === "light" || context.theme === "dark")) {
      document.documentElement.style.colorScheme = context.theme;
    }
  }

  window.addEventListener("message", function (event) {
    var message = event.data;
    if (event.source !== parent || !message || message.jsonrpc !== "2.0") return;
    if (message.id !== undefined && message.id === started && !message.method) {
      if (message.result) theme(message.result.hostContext);
      send({ method: "ui/notifications/initialized", params: {} });
      return;
    }
    switch (message.method) {
      case "ui/notifications/tool-result":
        show(message.params);
        break;
      case "ui/notifications/host-context-changed":
        theme(message.params);
        break;
      case "ui/resource-teardown":
      case "ping":
        send({ id: message.id, result: {} });
        break;
      default:
        if (message.method && message.id !== undefined) {
          send({ id: message.id, error: { code: -32601, message: "this view does not answer " + message.method } });
        }
    }
  });

  /* A chart fits the frame's width, so a new width draws it again. */
  var width = document.documentElement.clientWidth;
  window.addEventListener("resize", function () {
    var now = document.documentElement.clientWidth;
    if (shown && now !== width) show(shown);
    width = now;
  });

  started = 1;
  send({
    id: started,
    method: "ui/initialize",
    params: { protocolVersion: PROTOCOL, appInfo: { name: VIEW, version: VERSION }, appCapabilities: {} },
  });

  var openai = window.openai;
  if (openai && openai.toolOutput) show({ structuredContent: openai.toolOutput });
  window.addEventListener("openai:set_globals", function (event) {
    var globals = event.detail && event.detail.globals;
    if (globals && globals.toolOutput) show({ structuredContent: globals.toolOutput });
  });
})();
