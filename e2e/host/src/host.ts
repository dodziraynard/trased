// A small chat-app stand-in: it does what the MCP Apps spec asks of a host, with the official host-side bridge.
import { AppBridge, PostMessageTransport, RESOURCE_MIME_TYPE, getToolUiResourceUri, isToolVisibilityAppOnly } from "@modelcontextprotocol/ext-apps/app-bridge";
import { Client, StreamableHTTPClientTransport } from "@modelcontextprotocol/client";

const q = new URLSearchParams(location.search);
const SANDBOX = q.get("sandbox")!;   // the sandbox page, on its own origin
const state: any = ((window as any).__host = { phase: "start", messages: [], context: [], links: [], modes: [], sizes: [], appCalls: [], errors: [], displayMode: "inline" });
const frame = document.getElementById("frame") as HTMLIFrameElement;
const fail = (e: unknown) => { state.errors.push(String(e)); state.phase = "failed"; console.error(e); };

async function main() {
	const client = new Client({ name: "test-host", version: "1.0.0" }, { capabilities: { extensions: { "io.modelcontextprotocol/ui": { mimeTypes: [RESOURCE_MIME_TYPE] } } } } as any);
	await client.connect(new StreamableHTTPClientTransport(new URL("/mcp", location.origin)));
	state.server = { capabilities: client.getServerCapabilities(), instructions: client.getInstructions?.() };
	const all = (await client.listTools()).tools;
	// What the model may see and call: everything that is not for a view alone.
	state.modelTools = all.filter((t) => !isToolVisibilityAppOnly(t)).map((t) => t.name);
	state.appOnlyTools = all.filter((t) => isToolVisibilityAppOnly(t)).map((t) => t.name);
	const tool = all.find((t) => t.name === (q.get("tool") ?? "handoff"))!;
	const uri = getToolUiResourceUri(tool);
	state.resourceUri = uri;
	const input: Record<string, unknown> = { session_id: q.get("session") };
	if (q.get("reason")) input.reason = q.get("reason");
	if (q.get("handoff")) input.handoff_id = q.get("handoff");
	// "replay": the conversation is being opened again, and the host sends the result it stored the first time.
	const resultPromise = q.get("noresult") ? new Promise<any>(() => {}) : q.get("replay") ? Promise.resolve(JSON.parse(decodeURIComponent(escape(atob(q.get("replay")!))))) : client.callTool({ name: tool.name, arguments: input });
	resultPromise.then((r) => { state.toolResult = r; document.getElementById("model")!.textContent = (r.content as any)?.[0]?.text ?? ""; });
	(window as any).__callAsModel = (name: string, args: any) => client.callTool({ name, arguments: args });
	if (!uri) { state.phase = "no-view"; return; }

	const resource = await client.readResource({ uri });
	const content: any = resource.contents[0];
	if (content.mimeType !== RESOURCE_MIME_TYPE) throw new Error("wrong MIME type " + content.mimeType);
	const csp = content._meta?.ui?.csp;
	state.csp = csp;

	frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms");
	const ready = new Promise<void>((resolve) => {
		const on = ({ source, data }: MessageEvent) => { if (source === frame.contentWindow && data?.method === "ui/notifications/sandbox-proxy-ready") { removeEventListener("message", on); resolve(); } };
		addEventListener("message", on);
	});
	const sandboxUrl = new URL(SANDBOX);
	if (csp) sandboxUrl.searchParams.set("csp", JSON.stringify(csp));
	frame.src = sandboxUrl.href;
	await ready;

	const maxHeight = Number(q.get("maxh") ?? 800);
	const modes = q.get("nofull") ? ["inline"] : ["inline", "fullscreen"];
	const caps = client.getServerCapabilities();
	const bridge = new AppBridge(client, { name: "test-host", version: "1.0.0" }, { openLinks: {}, serverTools: q.get("notools") ? undefined : caps?.tools, serverResources: caps?.resources, updateModelContext: { text: {} } } as any, {
		hostContext: {
			theme: (q.get("theme") as any) ?? "light",
			platform: (q.get("platform") as any) ?? "web",
			displayMode: "inline",
			availableDisplayModes: modes,
			containerDimensions: { maxHeight },
			deviceCapabilities: { touch: q.get("platform") === "mobile", hover: q.get("platform") !== "mobile" },
			safeAreaInsets: { top: 0, right: 0, bottom: Number(q.get("inset") ?? 0), left: 0 },
			styles: { variables: {} as any }
		}
	} as any);
	bridge.onmessage = async (params) => { state.messages.push(params); document.getElementById("after")!.textContent = JSON.stringify(params); return {}; };
	bridge.onupdatemodelcontext = async (params) => { state.context.push(params); return {}; };
	bridge.onopenlink = async (params) => { state.links.push(params.url); return {}; };
	bridge.onloggingmessage = () => {};
	bridge.onsizechange = ({ width, height }) => {
		state.sizes.push({ width, height });
		if (height !== undefined && state.displayMode === "inline") frame.style.height = `${Math.min(height, maxHeight)}px`;
	};
	bridge.onrequestdisplaymode = async (params) => {
		const mode = modes.includes(params.mode) ? params.mode : state.displayMode;
		state.displayMode = mode; state.modes.push(mode);
		frame.classList.toggle("full", mode === "fullscreen");
		frame.style.height = mode === "fullscreen" ? "" : `${Math.min(state.sizes.at(-1)?.height ?? 0, maxHeight)}px`;
		bridge.sendHostContextChange({ displayMode: mode as any });
		return { mode: mode as any };
	};
	// The view's calls to the server go through the bridge and the client; note which tools it used.
	const send = (client as any).request.bind(client);
	(client as any).request = (req: any, ...rest: any[]) => { if (req?.method === "tools/call") state.appCalls.push(req.params?.name); return send(req, ...rest); };

	const initialized = new Promise<void>((resolve) => { bridge.oninitialized = () => resolve(); });
	await bridge.connect(new PostMessageTransport(frame.contentWindow!, frame.contentWindow!));
	// A host that will not pass the view's calls on to the server.
	if (q.get("notools")) bridge.oncalltool = async () => { throw new Error("This host does not let views call tools."); };
	await bridge.sendSandboxResourceReady({ html: content.text, csp });
	await initialized;
	state.appCapabilities = bridge.getAppCapabilities?.();
	bridge.sendToolInput({ arguments: input });
	resultPromise.then((r) => bridge.sendToolResult(r as any));
	(window as any).__bridge = bridge;
	state.phase = "mounted";
}
main().catch(fail);
