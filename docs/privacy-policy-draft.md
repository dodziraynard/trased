# Privacy policy: draft changes for saved profiles

Status: **published on 14 December 2026**, extended to cover the vault's saved logins and
hand-offs, which shipped after this draft was written. The page is
`trased-web/app/routes/privacy-policy.tsx`; this file is kept as the record of why.

Still true of the published text: account deletion is done by writing to
founders@trased.dev. There is no delete-account button in the product yet.

## Why

The policy says a session's cookies "exist only while the session is open" and that the
browser "is destroyed with all of it". That stopped being the whole picture when named
profiles shipped: a session opened with a profile name saves its cookies and site storage
for the next session with that name.

## Section 2, "What happens in a browser session": replace the first paragraph

Current:

> Each session runs in a new browser. The pages it loads, the cookies it is given, and
> everything typed into it exist only while the session is open. When the session closes,
> the browser is destroyed with all of it.

Proposed:

> Each session runs in a new browser. The pages it loads and everything typed into it
> exist only while the session is open. When the session closes, the browser is destroyed.
>
> If you open a session with a profile name, we keep that browser's cookies and site
> storage when it closes, so that your next session with the same name starts signed in.
> A session opened without a profile name keeps nothing.
>
> Saved profiles are encrypted before they are stored, with a key that is separate for
> each account. We do not read them, and we use them only to start your own sessions. You
> can list your profiles and delete any of them through the API at any time; deleting a
> profile removes its saved cookies and site storage for good. Deleting your account
> deletes all of its profiles.

## Section 5, security: add one sentence

After "API keys and access tokens are stored only as hashes…":

> Saved profiles are encrypted at rest.

## Section 6, "Cookies": replace the last sentence

Current:

> Those cookies belong to the session's browser and are destroyed with it.

Proposed:

> Those cookies belong to the session's browser. They are destroyed with it unless the
> session was opened with a profile name, in which case they are saved with that profile.

## Before publishing, confirm these are true

- `TRASED_VAULT_KEY` is set in production and the admin page shows 0 unencrypted profiles.
- Deleting an account deletes its profiles. **This is not built yet**: there is no
  account deletion in the product today. Either build it or drop that sentence.
- "We do not read them" matches how support and debugging are done.
