Give your agent a real Chrome in the cloud. Add one address to your MCP client and it can open a page, read it, click through it, type into it and bring back what it finds.

```
https://api.trased.dev/mcp
```

Works in Claude Code, Claude Desktop, Cursor, Codex, Windsurf, VS Code, Gemini CLI, Zed, Hermes and any other MCP client.

## Connect Claude Code

From your terminal:

```bash
claude mcp add --transport http trased https://api.trased.dev/mcp
```

Or add it to a project's `.mcp.json`:

```json
{
	"mcpServers": {
		"trased": { "type": "http", "url": "https://api.trased.dev/mcp" }
	}
}
```

Restart Claude Code and it opens Trased's page to connect. Sign in with Google or an email link, press Allow, and the tools appear.

## Connect Claude Desktop or claude.ai

Open Settings, then Connectors, add a custom connector pointing at `https://api.trased.dev/mcp`, and leave the OAuth fields blank. The first time you connect, Trased asks you to sign in and allow the app.

## Connect Cursor

Add it to `~/.cursor/mcp.json`:

```json
{
	"mcpServers": {
		"trased": { "url": "https://api.trased.dev/mcp" }
	}
}
```

## Connect VS Code

Add it to `.vscode/mcp.json`:

```json
{
	"servers": {
		"trased": { "type": "http", "url": "https://api.trased.dev/mcp" }
	}
}
```

## Connect Codex, Windsurf, Gemini CLI, Zed, Hermes and others

Add a remote MCP server over HTTP with the address `https://api.trased.dev/mcp`. For a client that only runs local commands, this bridge connects it:

```bash
npx mcp-remote https://api.trased.dev/mcp
```

## How connecting works

The first time a client connects, it opens a Trased page where you sign in with Google or an email link and press Allow. A new account is made the first time you sign in. Trased creates a key for that app, named after it, on your [API keys](https://trased.dev/dashboard) page. Revoke the key there and the app is disconnected. You can also connect with a key you already have: choose "Use an API key instead" on that page.

A client that can't open a sign-in page can send the key itself, as a header:

```
Authorization: Bearer YOUR_API_KEY
```

## Tools

| Tool         | What it does                                                                                                                |
| ------------ | --------------------------------------------------------------------------------------------------------------------------- |
| `open`       | Start a browser on a URL. Returns the session id and the screen as text, with an id in brackets on each control, such as `[12 Sign in]`. Takes an optional `profile` name to start signed in. |
| `look`       | What is on screen now: headings, text, rows on one line each, and the controls with their ids. Options: `urls` says where each link goes, `controls` keeps only lines with a control, `section` gives the part of the page under a heading. |
| `scroll`     | Most of a screen down or up. Returns the lines that came into view.                                                         |
| `find`       | The lines anywhere on the page with all of your words, each with the line after it, marked if they are above or below the screen. |
| `read`       | The whole page as markdown, below the fold included.                                                                        |
| `click`      | A real mouse click on a control, by id. Returns what changed on screen, or the new page. Refused with a reason if something covers the control. |
| `hover`      | Move the mouse over a control without clicking, to open a menu or show a row's hidden actions. Returns what changed.       |
| `drag`       | Drag a control and drop it on another (`to`), or on words shown where it should go (`to_text`), for sortable lists and boards. A drop below the screen is scrolled to while the control is held. Returns what changed. |
| `type`       | Replace a field's contents. Set `submit` to press Enter afterwards. Returns what changed.                                   |
| `select`     | Choose an option in a dropdown by the words it shows. Returns what changed.                                                 |
| `upload`     | Give a file field a file from an http or https address. Takes the field, or the button that opens it. Returns what changed. |
| `press`      | Press Enter, Tab or Escape where the focus is. Returns what changed.                                                        |
| `navigate`   | Go to another URL in the same session, keeping its cookies and sign-in.                                                     |
| `tab`        | List the session's tabs, or switch to one. A tab a link or sign-in popup opens is announced in the next answer, and when a popup closes itself, work goes back to the tab that opened it. |
| `screenshot` | A PNG of the screen. Set `full_page` for the whole page.                                                                    |
| `login`      | Fill a sign-in or sign-up form without seeing the password: `fill` types the login your vault holds for this site, `create` makes and saves a new one. |
| `handoff`    | Hand the browser to you for a step only you can do, in the conversation or by link. What you type is never shown to the agent. |
| `handoff_wait` | Wait for you to finish. Returns the moment you press Done.                                                                |
| `close`      | End the session. A profile's cookies and sign-ins are saved first; the browser is destroyed with everything else in it.     |


## Signing in

Go to the site's sign-in or sign-up page and call `login`. Any session works, with or without a profile.

- `create` with a `username` makes a strong password, saves it to your vault and types it into the form.
- `fill` types the login your vault holds for that site.

Your agent never sees the password, and neither does the app it runs in. Trased types it into the page, then removes it from everything the session returns: page text, markdown, addresses and screenshots. A login is only typed on the site it was saved for, only on an https page, and only into a password field.

### The vault

Your logins live in the [vault](https://trased.dev/vault), and you choose which agents may use each one. An agent is an API key, shown with the apps connected through it. A login an agent creates is open to that agent. A login you add yourself is open to the agents you tick.

When an agent reaches a sign-in page and has no login it may use, `login` answers with a link. Open it and the vault shows the form with the site filled in and that agent ticked, or the saved login with one button to allow the agent. Then tell the agent to try again.

## When your agent needs you

Some steps are yours alone: signing in to an account of your own, approving a two-factor prompt, solving a CAPTCHA. For these your agent calls `handoff` and steps back until you are done.

- **In the conversation.** In a chat app that shows MCP Apps, such as Claude, a card appears in the chat. Press **Open the browser** and your agent's browser fills the view. Tap, type and scroll as you would on the site, then press **Done**.
- **By link.** Every hand-off also comes with a link. It opens the same browser in a tab on any device, signed in to your Trased account. The link stays good for 10 minutes.

The bar at the top always shows the real site's address. What you type goes to the site and your agent can't see it; a password you type stays hidden from everything the agent reads afterwards. You have 15 minutes with the browser. Press **Done** and your agent carries on from the page you left. With a profile, the sign-in is saved at that moment, so next time there is nothing to hand over.

If you press **Done** with a password typed and the site's own button not yet pressed, Trased asks before handing back.

### When the step belongs to someone else

An agent working for your product may need one of your customers to sign in. Ask for a guest link: `handoff` with `for: "guest"`. The link opens with no Trased account. Your customer sees the site and your `label`, presses **Open the browser**, and that browser keeps the link; then the same live view and Done button. The link waits up to 20 minutes for that press. Name your site in `embed_origins` to show the browser inside your own page. The [API reference](/docs/api#tag/hand-off) has the request and a frame example.

## Staying signed in

Tell your agent to use a profile, and a sign-in lasts from one session to the next:

> Open app.example.com with the profile "acme-admin" and sign in. Next time, use the same profile.

`open` takes a `profile` name. The session starts with the cookies and site storage the last session with that name ended with, and saves them again when it closes. One session uses a profile at a time. Profiles belong to your account, and you can list and delete them through the [API](https://trased.dev/docs/api#tag/profiles).

## Examples

Ask in your own words. Here are three things to try.

**Read a page**

> Open news.ycombinator.com and tell me the top five stories.

**Work through a form**

> Go to our staging site, sign in with the test account, and check that the export button on Reports downloads a CSV.

**Check a layout**

> Take a full-page screenshot of our pricing page and tell me if anything overlaps.

## What Trased handles

- **Cookie banners** are accepted as pages load, so your agent sees the page.
- **Passwords and one-time codes** your agent types never come back in what it reads.
- **Steps only you can do** come to you as a hand-off, in the conversation or by link, and your agent waits.
- **Private addresses** such as localhost and cloud metadata are refused.
- **Sign-ins** are saved when a session with a profile closes, including one that times out.
- **Idle sessions** close after 5 minutes without a call, and every session closes at 20 minutes.

## Limits

Your plan sets how many browsers can be open at once and how much browser time you have each month: see [pricing](https://trased.dev/pricing). When a limit is reached, `open` answers with the reason.
