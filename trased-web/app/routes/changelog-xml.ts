import { changeId, changelog } from "~/content/changelog";
import { SITE } from "~/lib/site";

const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

// Prerendered to /changelog.xml: the changelog as an Atom feed, for feed readers.
export function loader() {
	const entries = changelog
		.map((c) => {
			const url = `${SITE}/changelog#${changeId(c)}`;
			const text = [c.body, c.more].filter(Boolean).join(" ");
			return `  <entry>
    <id>${escape(url)}</id>
    <title>${escape(c.title)}</title>
    <link href="${escape(url)}"/>
    <updated>${c.date}T12:00:00Z</updated>
    <category term="${escape(c.tag)}"/>
    <summary>${escape(text)}</summary>
  </entry>`;
		})
		.join("\n");
	const feed = `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>${SITE}/changelog</id>
  <title>Trased changelog</title>
  <subtitle>What's new in Trased</subtitle>
  <link href="${SITE}/changelog"/>
  <link rel="self" href="${SITE}/changelog.xml"/>
  <updated>${changelog[0].date}T12:00:00Z</updated>
  <author><name>Trased</name></author>
${entries}
</feed>
`;
	return new Response(feed, { headers: { "Content-Type": "application/atom+xml; charset=utf-8" } });
}
