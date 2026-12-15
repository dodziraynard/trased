// The public API as an OpenAPI document. It is served at /openapi.json, and the reference at
// /docs/api is rendered from it, so what's written here is what developers read.
// The handlers are in crates/trased-api/src/server/handlers/sessions.rs.

export const API = "https://api.trased.dev";
const SITE = "https://trased.dev";

const SESSION_ID = "lHOceqX1yR7D3NEB";
const VIEWPORT = { width: 1280, height: 800 };
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAA…";
const MARKDOWN = "# Example Domain\n\nThis domain is for use in documentation examples without needing permission.";
const CAPTURED = { url: "https://example.com/", title: "Example Domain", status: 200, viewport: VIEWPORT };

const DESCRIPTION = `Trased gives your code a real Chrome in the cloud.

Read or picture a page with one call, or open a session and work in it: look at the page, click, type, and take what you need. Every browser is new, and is destroyed when you are done.

## Quickstart

Create a key in your [dashboard](${SITE}/dashboard), then read a page:

\`\`\`bash
curl ${API}/v1/capture \\
  -H "Authorization: Bearer $TRASED_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com", "markdown": true}'
\`\`\`

Ask for a screenshot instead and the picture comes back in the same JSON, base64-encoded:

\`\`\`bash
curl ${API}/v1/capture \\
  -H "Authorization: Bearer $TRASED_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com", "screenshot": true, "full_page": true}'
\`\`\`

\`\`\`json
{
  "url": "https://example.com/",
  "title": "Example Domain",
  "status": 200,
  "viewport": { "width": 1280, "height": 800 },
  "screenshot": { "format": "png", "data": "iVBORw0KGgoAAAANSUhEUgAA…" }
}
\`\`\`

Decode \`screenshot.data\` to get the PNG, for example with \`jq -r .screenshot.data | base64 -d > page.png\`. A session's own [screenshot](#tag/outputs/GET/v1/sessions/{id}/screenshot) endpoint answers with the PNG itself.

For a page your agent has to sign in to or click through, open a session:

\`\`\`bash
curl ${API}/v1/sessions \\
  -H "Authorization: Bearer $TRASED_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://example.com"}'
\`\`\`

Keep the \`id\` it answers with. Read the screen with [look](#tag/look-and-act/GET/v1/sessions/{id}/look), act on it with [act](#tag/look-and-act/POST/v1/sessions/{id}/act), and close the session when you are done.

Using an agent? The same browser is an MCP server: see [Browser MCP](${SITE}/docs/mcp).

## How a session reads a page

\`look\` answers with the screen as text, in reading order. Things on one row share a line, and every control has an id in brackets:

\`\`\`
# Sign in
[3 textbox Email]
[4 textbox Password]
[6 button Sign in] [7 Forgot your password?]
↓ more below
\`\`\`

A link has no role word. Pass an id to \`act\` to click it, type into it, hover over it, drag it, choose from it or give it a file. An id stays with its control until the page loads a new document. \`look\` can also find lines anywhere on the page, read one section under a heading, or say where each link goes; \`act\` scrolls.

## Staying signed in

Give a session a \`profile\` name and it starts with the cookies and site storage the last session with that name ended with, then saves them again when it closes. Sign in once, and later sessions with the same profile are already signed in:

\`\`\`bash
curl ${API}/v1/sessions \\
  -H "Authorization: Bearer $TRASED_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"url": "https://app.example.com/login", "profile": "acme-admin"}'
\`\`\`

One session uses a profile at a time. Close the session to save it; a session that times out is saved too. \`/v1/capture\` takes \`profile\` as well, so one call can read a signed-in page. See [Profiles](#tag/profiles).

## Use your own Playwright, Puppeteer or Stagehand code

A new session answers with a \`cdp_url\`. Connect any DevTools client to it, and your own code drives the session's browser, on the page the session opened:

\`\`\`python
import requests
from playwright.sync_api import sync_playwright

s = requests.post("${API}/v1/sessions", headers={"Authorization": f"Bearer {key}"},
                  json={"url": "https://example.com"}).json()
with sync_playwright() as p:
    browser = p.chromium.connect_over_cdp(s["cdp_url"])
    page = browser.contexts[0].pages[0]
    print(page.title())
    browser.close()
requests.delete(f"${API}/v1/sessions/{s['id']}", headers={"Authorization": f"Bearer {key}"})
\`\`\`

Puppeteer:

\`\`\`js
const browser = await puppeteer.connect({ browserWSEndpoint: session.cdp_url, defaultViewport: null });
const [page] = await browser.pages();
\`\`\`

Stagehand 3:

\`\`\`js
const stagehand = new Stagehand({ env: "LOCAL", localBrowserLaunchOptions: { cdpUrl: session.cdp_url } });
await stagehand.init();
const [page] = stagehand.context.pages();
\`\`\`

The \`cdp_url\` carries a secret for that session alone, so keep it as you would a key. A client that can send headers can connect to \`wss://api.trased.dev/v1/sessions/{id}/cdp\` with your API key as \`Authorization: Bearer\` instead: Playwright's \`connect_over_cdp(url, headers=...)\`, Puppeteer's \`connect({ browserWSEndpoint, headers })\` and Stagehand's \`cdpHeaders\` all take one.

Being connected counts as using the session, so it stays open while your code is attached, up to its 20 minutes. Closing your client leaves the session open; close it with [DELETE](#tag/sessions/DELETE/v1/sessions/{id}) to stop the clock. If the connection drops while Trased updates, connect to the same \`cdp_url\` again: the page is as you left it.

A session your own code has connected to signs in with your own code: from then on the vault's [login](#tag/vault) is not used in it. The session's other calls, look, act and hand-off among them, keep working alongside your client.

## What Trased does for you

- **Cookie banners** are accepted as a page loads, in the page and in its frames.
- **Passwords and one-time codes** typed into a page are removed from look, markdown and snapshots before they leave the browser.
- **Alert and confirm boxes** are accepted, and the next look says so in \`notes\`.
- **Private addresses** (localhost, 10.x, 192.168.x, cloud metadata) are refused.

## Limits

A session closes after 5 minutes without a call, and at 20 minutes. An account keeps up to 50 profiles. Your plan sets how many browsers you can have open at once and how much browser time you have each month: see [pricing](${SITE}/pricing). A viewport is between 320×240 and 3840×3840, so 4K fits in either orientation. A size outside that is brought to the nearest one allowed, and the answer's \`viewport\` says what was used.

## Errors

A refused request answers with its reason as \`{ "error": "..." }\`.

| Status | What it means |
| --- | --- |
| \`400\` | The request can't be done as written: a URL that isn't http or https, a private address, or a missing field. |
| \`401\` | No API key, or one that is wrong or revoked. |
| \`402\` | Your plan's limit: all its browsers are in use, or this month's browser time is used up. The message says which. |
| \`404\` | No such session. It may have closed after sitting idle. |
| \`409\` | A person has this session's browser for a [hand-off](#tag/hand-off). Wait for it to end. |
| \`502\` | The browser could not do it, such as a page that would not open. |
| \`503\` | No browser is free right now. Try again shortly. |`;

const error = (description: string, example: string) => ({
	description,
	content: { "application/json": { schema: { $ref: "#/components/schemas/Error" }, example: { error: example } } }
});
const refusals = {
	"401": error("No API key, or one that is wrong or revoked.", "Missing or invalid API key. Send it as: Authorization: Bearer <key>"),
	"404": error("No such session.", "No such session. It may have closed after sitting idle.")
};
const opening = {
	"400": error("The URL can't be opened.", "Private and local addresses can't be opened"),
	"401": refusals["401"],
	"402": error(
		"Your plan's limit is reached.",
		"The Free plan runs one browser at a time. Close the session you have open, or upgrade for more."
	),
	"503": error("No browser is free.", "No browser is free right now. Try again shortly.")
};
const sessionId = {
	name: "id",
	in: "path",
	required: true,
	description: "The session's id, from opening it.",
	schema: { type: "string" },
	example: SESSION_ID
};
const json = (schema: string, example: object) => ({ "application/json": { schema: { $ref: `#/components/schemas/${schema}` }, example } });

export const openapi = {
	openapi: "3.1.0",
	info: {
		title: "Trased API",
		version: "1",
		description: DESCRIPTION,
		contact: { name: "Trased", email: "founders@trased.dev", url: SITE }
	},
	servers: [{ url: API }],
	security: [{ apiKey: [] }],
	tags: [
		{ name: "Capture", description: "One call for a page you only want to read or picture." },
		{
			name: "Sessions",
			description: "A browser that stays open while you work in it, so cookies and sign-ins carry from one step to the next."
		},
		{ name: "Look and act", description: "Read what is on screen, then click, hover, drag, type, choose, upload and press keys." },
		{ name: "Outputs", description: "Take the page away: as markdown, as a picture, or whole." },
		{
			name: "Hand-off",
			description:
				"For a step only a person can do: signing in to an account of their own, a two-factor prompt, a CAPTCHA. The agent hands its browser to the person who owns the key, waits, and carries on from the page they leave. A guest link hands it to someone with no Trased account, such as a customer of your own product, on its own page or inside a frame on yours."
		},
		{
			name: "Profiles",
			description:
				"A browser that stays signed in. A profile holds the cookies and site storage a session ended with, under a name you choose, and belongs to your account."
		},
		{
			name: "Vault",
			description: `The logins your account holds. Each one lists the API keys that may sign in with it, and starts with the key that created it or the ones you tick on the [Vault page](${SITE}/vault). Passwords go in and are typed into sites; they are never returned.`
		}
	],
	paths: {
		"/v1/capture": {
			post: {
				tags: ["Capture"],
				operationId: "capture",
				summary: "Capture a page",
				description:
					"Opens a browser on the URL, takes what you ask for, and destroys the browser. Ask for `markdown`, a `screenshot`, or both.",
				requestBody: {
					required: true,
					content: {
						"application/json": {
							schema: { $ref: "#/components/schemas/CaptureRequest" },
							examples: {
								markdown: { summary: "Read a page", value: { url: "https://example.com", markdown: true } },
								screenshot: {
									summary: "Full-page screenshot at a phone's width",
									value: {
										url: "https://example.com",
										screenshot: true,
										full_page: true,
										viewport: { width: 390, height: 844 },
										delay_ms: 1000
									}
								}
							}
						}
					}
				},
				responses: {
					"200": {
						description:
							"The capture. `markdown` and `truncated` are present when you asked for markdown, and `screenshot` when you asked for a screenshot.",
						content: {
							"application/json": {
								schema: { $ref: "#/components/schemas/Capture" },
								examples: {
									markdown: { summary: "Markdown", value: { ...CAPTURED, markdown: MARKDOWN, truncated: false } },
									screenshot: {
										summary: "Screenshot",
										value: { ...CAPTURED, viewport: { width: 390, height: 844 }, screenshot: { format: "png", data: PIXEL } }
									},
									both: {
										summary: "Markdown and screenshot",
										value: { ...CAPTURED, markdown: MARKDOWN, truncated: false, screenshot: { format: "png", data: PIXEL } }
									}
								}
							}
						}
					},
					...opening
				}
			}
		},
		"/v1/sessions": {
			post: {
				tags: ["Sessions"],
				operationId: "openSession",
				summary: "Open a session",
				description: "Starts a new browser on the URL and waits for the page to load.",
				requestBody: {
					required: true,
					content: { "application/json": { schema: { $ref: "#/components/schemas/OpenRequest" }, example: { url: "https://example.com" } } }
				},
				responses: {
					"201": {
						description: "The session, open on the page.",
						content: json("Session", {
							id: SESSION_ID,
							url: "https://example.com/",
							title: "Example Domain",
							viewport: VIEWPORT,
							profile: null,
							idle_timeout_seconds: 300,
							max_seconds: 1200,
							cdp_url: `wss://api.trased.dev/v1/sessions/${SESSION_ID}/cdp?token=cdp_8kQ2…`
						})
					},
					...opening
				}
			}
		},
		"/v1/sessions/{id}/cdp": {
			get: {
				tags: ["Sessions"],
				operationId: "connectSession",
				summary: "Connect your own code",
				description:
					"A WebSocket that speaks Chrome's DevTools protocol, for Playwright, Puppeteer, Stagehand or any DevTools client. Connect to the session's `cdp_url`, or to this address with your API key as `Authorization: Bearer`. The introduction above shows each library.",
				parameters: [sessionId],
				responses: {
					"101": { description: "Connected: DevTools messages pass both ways until either side closes or the session ends." },
					...refusals
				}
			}
		},
		"/v1/sessions/{id}": {
			get: {
				tags: ["Sessions"],
				operationId: "getSession",
				summary: "Get a session",
				description: "Where the session is now and how long it has been open.",
				parameters: [sessionId],
				responses: {
					"200": {
						description: "The session.",
						content: json("SessionState", {
							id: SESSION_ID,
							url: "https://example.com/",
							title: "Example Domain",
							viewport: VIEWPORT,
							age_seconds: 42
						})
					},
					...refusals
				}
			},
			delete: {
				tags: ["Sessions"],
				operationId: "closeSession",
				summary: "Close a session",
				description: "Destroys the browser, with its cookies and everything typed into it. Browser time stops counting.",
				parameters: [sessionId],
				responses: { "204": { description: "Closed." }, ...refusals }
			}
		},
		"/v1/sessions/{id}/navigate": {
			post: {
				tags: ["Sessions"],
				operationId: "navigate",
				summary: "Go to a URL",
				description: "Loads another page in the same session, keeping its cookies and sign-in.",
				parameters: [sessionId],
				requestBody: {
					required: true,
					content: {
						"application/json": { schema: { $ref: "#/components/schemas/NavigateRequest" }, example: { url: "https://example.org" } }
					}
				},
				responses: {
					"200": {
						description: "The page it landed on.",
						content: json("Page", { url: "https://example.org/", title: "Example Domain", viewport: VIEWPORT, status: 200 })
					},
					"400": opening["400"],
					...refusals
				}
			}
		},
		"/v1/sessions/{id}/look": {
			get: {
				tags: ["Look and act"],
				operationId: "look",
				summary: "Look at the page",
				description:
					"What is on screen now, as text in reading order: headings, text, rows on one line each, and each control with its id in brackets. A first line of `↑ more above` or a last line of `↓ more below` says there is more to scroll to.",
				parameters: [
					sessionId,
					{ name: "urls", in: "query", description: "Say where each link goes: `[7 Pricing → /pricing]`.", schema: { type: "boolean" } },
					{ name: "controls", in: "query", description: "Only the lines with a control on them.", schema: { type: "boolean" } },
					{
						name: "section",
						in: "query",
						description: "Words from a heading. Answers with the part of the page under that heading, on screen or not.",
						schema: { type: "string" }
					},
					{
						name: "find",
						in: "query",
						description: "Words to find. Answers with the lines anywhere on the page that have all of them, each marked `(above)` or `(below)` when it is off screen.",
						schema: { type: "string" }
					}
				],
				responses: {
					"200": {
						description: "The screen as text.",
						content: json("Look", {
							url: "https://app.example.com/login",
							title: "Sign in",
							controls: 4,
							bytes: 101,
							text: "# Sign in\n[3 textbox Email]\n[4 textbox Password]\n[6 button Sign in] [7 Forgot your password?]\n↓ more below",
							notes: ['A cookie banner was accepted for you ("Accept all").'],
							more_above: false,
							more_below: true
						})
					},
					...refusals
				}
			}
		},
		"/v1/sessions/{id}/act": {
			post: {
				tags: ["Look and act"],
				operationId: "act",
				summary: "Click, hover, drag, type, choose, upload, press a key, scroll or switch tab",
				description:
					"`click` is a real mouse click on a control. `hover` moves the mouse over one without clicking, to open a menu or show a row's hidden actions. `drag` drags a control and drops it on another (`to`) or on words shown where it should go (`to_text`), scrolling to a drop below the screen while it is held. `type` replaces a field's contents. `select` chooses a dropdown option by the words it shows. `upload` gives a file field, or the button that opens one, the file at `url`, of any size. `press` sends Enter, Tab or Escape to the page. `scroll` moves most of a screen down or up and answers with the lines that came into view, in the same shape as a look. `tab` lists the session's tabs, or switches to the one numbered `tab`: a link or sign-in popup can open one. An action the page refuses answers `200` with `ok: false` and the reason.",
				parameters: [sessionId],
				requestBody: {
					required: true,
					content: {
						"application/json": {
							schema: { $ref: "#/components/schemas/ActRequest" },
							examples: {
								type: { summary: "Type into a field", value: { action: "type", id: 3, text: "dana@acme.com" } },
								click: { summary: "Click a control", value: { action: "click", id: 6 } },
								hover: { summary: "Open a menu", value: { action: "hover", id: 9 } },
								drag: { summary: "Drag a card to a column", value: { action: "drag", id: 14, to_text: "Done" } },
								select: { summary: "Choose an option", value: { action: "select", id: 5, option: "United Kingdom" } },
								upload: { summary: "Attach a file", value: { action: "upload", id: 8, url: "https://files.example.com/invoice.pdf" } },
								press: { summary: "Press a key", value: { action: "press", key: "Enter" } },
								scroll: { summary: "Scroll down", value: { action: "scroll", direction: "down" } },
								tab: { summary: "Switch to tab 2", value: { action: "tab", tab: 2 } }
							}
						}
					}
				},
				responses: {
					"200": {
						description: "What happened.",
						content: {
							"application/json": {
								schema: { $ref: "#/components/schemas/ActResult" },
								examples: {
									done: { summary: "Done", value: { ok: true, url: "https://app.example.com/reports", title: "Reports" } },
									refused: {
										summary: "Refused",
										value: { ok: false, error: 'covered: dialog "Before you continue" is on top of this element' }
									}
								}
							}
						}
					},
					"400": error("The action is missing something.", "click needs an id from look"),
					...refusals
				}
			}
		},
		"/v1/sessions/{id}/login": {
			post: {
				tags: ["Look and act"],
				operationId: "login",
				summary: "Sign in or sign up",
				description:
					"Fills the sign-in or sign-up form on screen without the password ever leaving Trased. `create` makes a strong password, saves it to your account's vault and types it into the password fields; the key that created it can use it from then on. `fill` types the login the vault holds for this site, when this key is on that login's access list. It works in any session, with or without a profile. A login is only typed on the site it was saved for, only on an https page, and only into a password field. From then on the password is removed from everything the session returns. Click the form's own button afterwards. When nothing is saved for the site, or this key has not been given the login, `error` says which and ends with a link to the Vault page: pass it to the account's owner, who adds the login or allows the key there, then call again.",
				parameters: [sessionId],
				requestBody: {
					required: true,
					content: {
						"application/json": {
							schema: { $ref: "#/components/schemas/LoginRequest" },
							examples: {
								create: { summary: "Sign up", value: { action: "create", username: "ada@acme.com" } },
								fill: { summary: "Sign in", value: { action: "fill" } }
							}
						}
					}
				},
				responses: {
					"200": {
						description: "What was filled, or why nothing was.",
						content: {
							"application/json": {
								schema: { $ref: "#/components/schemas/LoginResult" },
								examples: {
									filled: {
										summary: "Filled",
										value: {
											ok: true,
											site: "example.com",
											username: "ada@acme.com",
											filled: ["username", "password"],
											url: "https://app.example.com/login",
											title: "Sign in"
										}
									},
									refused: {
										summary: "Refused",
										value: {
											ok: false,
											error:
												"No login is saved for example.net. A login saved for one site is never used on another. Ask the person you work for to add it here, then try again: https://trased.dev/vault?add=example.net&agent=key_8f2c1d"
										}
									}
								}
							}
						}
					},
					...refusals
				}
			}
		},
		"/v1/sessions/{id}/handoff": {
			post: {
				tags: ["Hand-off"],
				operationId: "startHandoff",
				summary: "Hand the browser to a person",
				description: `Starts a hand-off and returns a link. Give the link to the person who owns this key: it opens this session's browser on their own device, signed in to their Trased account, with the real site's address always in view. They tap, type and scroll as they would on the site and press Done. What they type is never returned to you, and a password they type is removed from everything the session returns afterwards.\n\nThe link stays good for 10 minutes, and the person has 15 minutes once it is open. Until the hand-off ends, every other call on this session answers \`409\`. With a profile, the sign-in is saved the moment they press Done.\n\nOver [MCP](${SITE}/docs/mcp) the same hand-off can show inside the conversation, with no link to open.\n\n### A link for your own customer\n\nSend \`"for": "guest"\` and the link opens with no Trased account. Use it when the person who must sign in is a customer of your product. The link opens on a short page naming the site and your reason, with one button, Open the browser. Loading the page, by a person or a link checker, leaves the link as it was. The browser that presses the button keeps it: a reload in that tab goes straight back in, and any other browser is turned away. \`expires_in\` is how many seconds the link waits for that press: 15 minutes unless you say, and at most 20 minutes, the longest a session lives. Once pressed, the person has 15 minutes. \`label\` is a short line they see, such as your product's name. While the link waits, the session stays open without further calls.\n\nTo show the browser inside your own page, name your site in \`embed_origins\` and put the link in a frame:\n\n\`\`\`html\n<iframe src="LINK" style="width:100%;height:640px;border:0"></iframe>\n<script>\n  addEventListener("message", (e) => {\n    if (e.origin === "${API}" && e.data?.source === "trased") console.log(e.data.state);\n  });\n</script>\n\`\`\`\n\nThe frame tells your page how it stands: \`shown\` when the page loads, \`opened\` when the person presses the button, then \`done\`, \`cancelled\`, \`expired\`, \`withdrawn\` or \`closed\`. A link opens in a frame only on the sites it names.`,
				parameters: [sessionId],
				requestBody: {
					required: false,
					content: {
						"application/json": {
							schema: {
								type: "object",
								properties: {
									reason: { type: "string", maxLength: 300, description: "One line the person sees, saying what you need them to do." },
									for: { type: "string", enum: ["owner", "guest"], default: "owner", description: "`guest` makes a link that opens with no Trased account, for the first browser that opens it." },
									expires_in: { type: "integer", minimum: 10, maximum: 1200, default: 900, description: "Guest links: seconds the link waits for the person to press Open the browser. At most 1200, the longest a session lives." },
									embed_origins: { type: "array", maxItems: 5, items: { type: "string", format: "uri" }, description: "Guest links: the sites that may show the link inside a frame, such as `https://app.example.com`." },
									label: { type: "string", maxLength: 80, description: "Guest links: a short line the person sees, such as your product's name." }
								}
							},
							examples: {
								owner: { summary: "To the person who owns the key", value: { reason: "Sign in to Acme so I can download the March invoice" } },
								guest: {
									summary: "To a customer of your product, inside your page",
									value: { for: "guest", reason: "Sign in to Acme", label: "Northwind Assistant", expires_in: 900, embed_origins: ["https://app.northwind.example"] }
								}
							}
						}
					}
				},
				responses: {
					"201": {
						description: "The hand-off has started.",
						content: {
							"application/json": {
								schema: { $ref: "#/components/schemas/Handoff" },
								examples: {
									owner: { summary: "To the person who owns the key", value: { id: "h4nd0ffId8f2c1dQ", status: "waiting", url: `${SITE}/handoff/3b1f…e9a2`, open_within_seconds: 600 } },
									guest: {
										summary: "A guest link",
										value: {
											id: "h4nd0ffId8f2c1dQ",
											status: "waiting",
											url: `${API}/handoff/g/7c2d…41bf`,
											for: "guest",
											open_within_seconds: 900,
											embed_origins: ["https://app.northwind.example"]
										}
									}
								}
							}
						}
					},
					"200": {
						description: "A hand-off is already open on this session. Its link was returned when it started.",
						content: { "application/json": { schema: { $ref: "#/components/schemas/Handoff" }, example: { id: "h4nd0ffId8f2c1dQ", status: "waiting" } } }
					},
					"400": error("This key can't hand off, or a guest link's settings are not ones it takes.", "A hand-off goes to the account that owns the key, and this key has no account. Use a key made in the dashboard."),
					...refusals
				}
			},
			delete: {
				tags: ["Hand-off"],
				operationId: "endHandoff",
				summary: "Take a hand-off back",
				description: "Ends an open hand-off before the person finishes. Its link stops working at once, anyone in the browser is told it ended, and the session is yours again.",
				parameters: [sessionId, { name: "id", in: "query", schema: { type: "string" }, description: "The hand-off to end. Left out, whichever is open." }],
				responses: {
					"200": {
						description: "The hand-off has ended.",
						content: { "application/json": { schema: { $ref: "#/components/schemas/Handoff" }, example: { id: "h4nd0ffId8f2c1dQ", status: "withdrawn" } } }
					},
					"401": refusals["401"],
					"404": error("No such session, or no open hand-off on it.", "This session has no open hand-off to end.")
				}
			},
			get: {
				tags: ["Hand-off"],
				operationId: "handoffStatus",
				summary: "Wait for the person",
				description:
					"Says how a hand-off stands. With `wait`, the call holds for up to that many seconds and answers the moment the person finishes, so a loop of these calls learns at once without asking often.",
				parameters: [
					sessionId,
					{ name: "id", in: "query", required: true, schema: { type: "string" }, description: "The hand-off's id." },
					{ name: "wait", in: "query", schema: { type: "integer", minimum: 0, maximum: 50, default: 0 }, description: "Seconds to wait for it to end." }
				],
				responses: {
					"200": {
						description: "How it stands.",
						content: {
							"application/json": {
								schema: { $ref: "#/components/schemas/Handoff" },
								examples: {
									waiting: { summary: "Still with the person", value: { id: "h4nd0ffId8f2c1dQ", status: "waiting" } },
									done: { summary: "Finished", value: { id: "h4nd0ffId8f2c1dQ", status: "done" } }
								}
							}
						}
					},
					"401": refusals["401"],
					"404": error("No such session, or no hand-off with that id on it.", "This session has no hand-off with that id.")
				}
			}
		},
		"/v1/sessions/{id}/markdown": {
			get: {
				tags: ["Outputs"],
				operationId: "markdown",
				summary: "Read the page as markdown",
				description: "The whole page, below the fold included: headings, text, links, lists and tables.",
				parameters: [
					sessionId,
					{
						name: "max_chars",
						in: "query",
						description: "Cut the markdown at this many characters. At most 400,000.",
						schema: { type: "integer" }
					}
				],
				responses: {
					"200": {
						description: "The page.",
						content: json("Markdown", {
							url: "https://example.com/",
							title: "Example Domain",
							markdown: "# Example Domain\n\nThis domain is for use in documentation examples without needing permission.",
							truncated: false
						})
					},
					...refusals
				}
			}
		},
		"/v1/sessions/{id}/screenshot": {
			get: {
				tags: ["Outputs"],
				operationId: "screenshot",
				summary: "Take a screenshot",
				description: "A PNG of the screen, or of the whole page from top to bottom.",
				parameters: [
					sessionId,
					{
						name: "full_page",
						in: "query",
						description: "The whole page, not only what is on screen.",
						schema: { type: "boolean", default: false }
					}
				],
				responses: {
					"200": { description: "The picture.", content: { "image/png": { schema: { type: "string", format: "binary" } } } },
					...refusals
				}
			}
		},
		"/v1/sessions/{id}/snapshots": {
			post: {
				tags: ["Outputs"],
				operationId: "snapshot",
				summary: "Snapshot the page",
				description:
					"The page itself, for rebuilding it elsewhere: the DOM with computed styles and positions, the accessibility tree, the same for each frame, and a screenshot. `dom` is Chrome's `DOMSnapshot.captureSnapshot` and `ax` its accessibility nodes.",
				parameters: [sessionId],
				responses: {
					"200": {
						description: "The snapshot.",
						content: json("Snapshot", {
							url: "https://example.com/",
							title: "Example Domain",
							viewport: VIEWPORT,
							computed_styles: ["display", "color", "font-size"],
							scrubbed_fields: 0,
							dom: { documents: [], strings: [] },
							ax: [],
							same_site_frames: [],
							frames: [],
							screenshot: { format: "png", data: PIXEL }
						})
					},
					...refusals
				}
			}
		},
		"/v1/profiles": {
			get: {
				tags: ["Profiles"],
				operationId: "listProfiles",
				summary: "List profiles",
				description: "Your saved profiles, the most recently used first. Their contents are never returned.",
				responses: {
					"200": {
						description: "The profiles.",
						content: {
							"application/json": {
								schema: { type: "object", properties: { profiles: { type: "array", items: { $ref: "#/components/schemas/Profile" } } } },
								example: {
									profiles: [{ name: "acme-admin", cookies: 14, created_at: "2026-12-13T13:25:14Z", updated_at: "2026-12-13T14:02:51Z" }]
								}
							}
						}
					},
					"401": refusals["401"]
				}
			}
		},
		"/v1/profiles/{name}": {
			delete: {
				tags: ["Profiles"],
				operationId: "deleteProfile",
				summary: "Delete a profile",
				description:
					"Erases the profile and the sign-ins it holds. The next session with that name starts empty. Logins in the vault stay.",
				parameters: [{ name: "name", in: "path", required: true, schema: { $ref: "#/components/schemas/ProfileName" } }],
				responses: {
					"204": { description: "Deleted." },
					"401": refusals["401"],
					"404": error("No profile has that name.", "No such profile")
				}
			}
		},
		"/v1/logins": {
			get: {
				tags: ["Vault"],
				operationId: "listLogins",
				summary: "List the logins this key can use",
				description:
					"The logins in the account's vault that this API key is on the access list of: where and for whom. Passwords are never returned. The account's owner adds logins, chooses which keys may use each, and deletes them on the Vault page.",
				responses: {
					"200": {
						description: "The logins.",
						content: {
							"application/json": {
								schema: {
									type: "object",
									properties: { logins: { type: "array", items: { $ref: "#/components/schemas/Login" } } }
								},
								example: {
									logins: [
										{
											site: "example.com",
											username: "ada@acme.com",
											source: "generated",
											created_at: "2026-12-14T18:02:11Z",
											last_used_at: "2026-12-14T18:30:40Z"
										}
									]
								}
							}
						}
					},
					"401": refusals["401"]
				}
			}
		}
	},
	components: {
		securitySchemes: { apiKey: { type: "http", scheme: "bearer", description: `An API key from your [dashboard](${SITE}/dashboard).` } },
		schemas: {
			ProfileName: {
				type: "string",
				pattern: "^[A-Za-z0-9_-]{1,64}$",
				description: "A saved profile to start from and save back to. A name you have not used yet starts a new, empty profile.",
				example: "acme-admin"
			},
			Profile: {
				type: "object",
				properties: {
					name: { type: "string" },
					cookies: { type: "integer", description: "How many cookies it holds." },
					created_at: { type: "string", format: "date-time" },
					updated_at: { type: "string", format: "date-time", description: "When a session last saved to it." }
				}
			},
			Error: {
				type: "object",
				required: ["error"],
				properties: { error: { type: "string", description: "Why the request was refused, in plain words." } }
			},
			Viewport: {
				type: "object",
				description: "The browser window's size in pixels. 1280×800 unless you set it.",
				properties: {
					width: { type: "integer", minimum: 320, maximum: 3840, default: 1280 },
					height: { type: "integer", minimum: 240, maximum: 3840, default: 800 }
				}
			},
			Image: {
				type: "object",
				properties: { format: { type: "string", enum: ["png"] }, data: { type: "string", description: "The picture, base64-encoded." } }
			},
			CaptureRequest: {
				type: "object",
				required: ["url"],
				properties: {
					url: { type: "string", description: "An http or https address." },
					markdown: { type: "boolean", default: false, description: "Return the page as markdown." },
					screenshot: { type: "boolean", default: false, description: "Return a PNG of the page." },
					full_page: { type: "boolean", default: false, description: "Picture the whole page, not only the screen." },
					viewport: { $ref: "#/components/schemas/Viewport" },
					delay_ms: {
						type: "integer",
						default: 0,
						maximum: 10000,
						description: "Wait this long after the page loads, for pages that animate in."
					},
					block_ads: { type: "boolean", default: true, description: "Don't load ads and trackers." },
					max_chars: { type: "integer", maximum: 400000, description: "Cut the markdown at this many characters." },
					profile: { $ref: "#/components/schemas/ProfileName" }
				}
			},
			Capture: {
				type: "object",
				properties: {
					url: { type: "string", description: "Where the page ended up, after redirects." },
					title: { type: "string" },
					status: { type: ["integer", "null"], description: "The site's HTTP status for the page." },
					viewport: { $ref: "#/components/schemas/Viewport" },
					markdown: { type: "string", description: "Present when you asked for markdown." },
					truncated: { type: "boolean", description: "Whether the markdown was cut at `max_chars`." },
					screenshot: { $ref: "#/components/schemas/Image" }
				}
			},
			OpenRequest: {
				type: "object",
				required: ["url"],
				properties: {
					url: { type: "string", description: "An http or https address." },
					viewport: { $ref: "#/components/schemas/Viewport" },
					block_ads: { type: "boolean", default: false, description: "Don't load ads and trackers." },
					profile: { $ref: "#/components/schemas/ProfileName" }
				}
			},
			Session: {
				type: "object",
				properties: {
					id: { type: "string" },
					url: { type: "string" },
					title: { type: "string" },
					viewport: { $ref: "#/components/schemas/Viewport" },
					profile: { type: ["string", "null"], description: "The saved profile the session is using, if any." },
					idle_timeout_seconds: { type: "integer", description: "The session closes after this long without a call." },
					max_seconds: { type: "integer", description: "The longest a session stays open." },
					cdp_url: {
						type: "string",
						description:
							"Where Playwright, Puppeteer, Stagehand or any DevTools client connects to drive this session's browser with your own code. It carries a secret for this session alone."
					}
				}
			},
			SessionState: {
				type: "object",
				properties: {
					id: { type: "string" },
					url: { type: "string" },
					title: { type: "string" },
					viewport: { $ref: "#/components/schemas/Viewport" },
					age_seconds: { type: "integer" }
				}
			},
			NavigateRequest: {
				type: "object",
				required: ["url"],
				properties: { url: { type: "string", description: "An http or https address." } }
			},
			Page: {
				type: "object",
				properties: {
					url: { type: "string" },
					title: { type: "string" },
					viewport: { $ref: "#/components/schemas/Viewport" },
					status: { type: ["integer", "null"], description: "The site's HTTP status for the page." }
				}
			},
			Look: {
				type: "object",
				properties: {
					url: { type: "string" },
					title: { type: "string" },
					controls: { type: "integer", description: "How many controls have an id." },
					bytes: { type: "integer", description: "The size of `text`." },
					text: { type: "string", description: "The screen, one line per heading, row or block of text." },
					more_above: { type: "boolean", description: "There is more of the page above the screen." },
					more_below: { type: "boolean", description: "There is more of the page below the screen." },
					notes: {
						type: "array",
						items: { type: "string" },
						description: "What Trased did since the last look, such as accepting a cookie banner."
					}
				}
			},
			ActRequest: {
				type: "object",
				required: ["action"],
				properties: {
					action: { type: "string", enum: ["click", "hover", "drag", "type", "select", "upload", "press", "scroll", "tab"] },
					id: { type: "integer", description: "The control's id from a look. For `click`, `hover`, `drag`, `type`, `select` and `upload`." },
					text: { type: "string", description: "What to type. For `type`." },
					to: { type: "integer", description: "The id of the control to drop it on. For `drag`." },
					to_text: { type: "string", description: "Or words shown where to drop it, for a spot with no id. For `drag`." },
					option: { type: "string", description: "The option as the dropdown shows it. For `select`." },
					url: { type: "string", description: "An http or https address of the file. For `upload`." },
					key: { type: "string", enum: ["Enter", "Tab", "Escape"], description: "For `press`." },
					direction: { type: "string", enum: ["down", "up"], description: "For `scroll`. Down when left out." },
					tab: { type: "integer", description: "The number of the tab to switch to. For `tab`; left out, the tabs are listed." }
				}
			},
			Handoff: {
				type: "object",
				required: ["id", "status"],
				properties: {
					id: { type: "string", description: "The hand-off's id, to wait with." },
					status: {
						type: "string",
						enum: ["waiting", "done", "cancelled", "expired", "withdrawn", "session closed"],
						description: "`waiting` while the person has the browser or has yet to open it. Then how it ended."
					},
					url: { type: "string", format: "uri", description: "The link for the person. Returned once, when the hand-off starts." },
					open_within_seconds: { type: "integer", description: "How long the link stays good before it is first opened." },
					for: { type: "string", enum: ["guest"], description: "Present on a guest link." },
					embed_origins: { type: "array", items: { type: "string" }, description: "Guest links: the sites that may show the link in a frame." }
				}
			},
			LoginRequest: {
				type: "object",
				required: ["action"],
				properties: {
					action: { type: "string", enum: ["fill", "create"] },
					username: {
						type: "string",
						description: "The username or email. Needed for `create`; for `fill` only when this key can use several logins for the site."
					},
					username_id: { type: "integer", description: "The id of the username field from the latest look, if it was not found." },
					password_id: { type: "integer", description: "The id of the password field from the latest look, if it was not found." },
					simple: { type: "boolean", description: "`create` only: letters and digits, for a site that rejected the first password." }
				}
			},
			LoginResult: {
				type: "object",
				properties: {
					ok: { type: "boolean" },
					site: { type: "string", description: "The site the login belongs to: the page's registrable domain." },
					username: { type: "string" },
					filled: { type: "array", items: { type: "string", enum: ["username", "password"] } },
					next: { type: "string", description: "What to do when only part of the sign-in was on this page." },
					note: { type: "string" },
					url: { type: "string" },
					title: { type: "string" },
					error: {
						type: "string",
						description: "Why nothing was filled, when `ok` is false. Ends with a Vault link when the owner can put it right."
					}
				}
			},
			Login: {
				type: "object",
				properties: {
					site: { type: "string" },
					username: { type: "string" },
					source: {
						type: "string",
						enum: ["generated", "saved"],
						description: "`generated` was made by Trased at sign-up; `saved` was added by the account's owner on the Vault page."
					},
					created_at: { type: "string", format: "date-time" },
					last_used_at: { type: "string", format: "date-time", nullable: true }
				}
			},
			ActResult: {
				type: "object",
				properties: {
					ok: { type: "boolean" },
					url: { type: "string", description: "Where the page is after the action." },
					title: { type: "string" },
					error: { type: "string", description: "Why the page refused, when `ok` is false." },
					tabs: {
						type: "array",
						description: "For `tab` with no number: the session's tabs.",
						items: {
							type: "object",
							properties: { number: { type: "integer" }, title: { type: "string" }, url: { type: "string" }, in_use: { type: "boolean" } }
						}
					}
				}
			},
			Markdown: {
				type: "object",
				properties: { url: { type: "string" }, title: { type: "string" }, markdown: { type: "string" }, truncated: { type: "boolean" } }
			},
			Snapshot: {
				type: "object",
				properties: {
					url: { type: "string" },
					title: { type: "string" },
					viewport: { $ref: "#/components/schemas/Viewport" },
					computed_styles: {
						type: "array",
						items: { type: "string" },
						description: "The style properties captured, in the order `dom` indexes them."
					},
					scrubbed_fields: { type: "integer", description: "How many passwords and codes were removed." },
					dom: { type: "object", description: "Chrome's DOM snapshot: documents, layout and strings." },
					ax: { type: "array", items: { type: "object" }, description: "The page's accessibility nodes." },
					same_site_frames: {
						type: "array",
						items: { type: "object" },
						description: "Accessibility trees of frames from the same site. Their DOM is inside `dom`."
					},
					frames: {
						type: "array",
						items: { type: "object" },
						description: "Frames from other sites, each with its own `dom` and `ax`, placed at `x`, `y`."
					},
					screenshot: { $ref: "#/components/schemas/Image" }
				}
			}
		}
	}
};
