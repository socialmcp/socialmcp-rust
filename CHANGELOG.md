# Changelog

## Unreleased

- X Articles: `PostCreateParams::new().article(Article::new(title).cover(id)).text(...)` publishes the text (Markdown) as a long-form post on X. `Part::article` does the same on a part, for `posts().update` and `Overrides`.
- `Post.kind` can be `PostKind::Article`; `NetworkInfo` has `articles` and `documents`; an account's `x` has `allows_articles`.

## 0.1.0

First release: posts (create, list, get, update, cancel, retry, delete, and the posts that changed since a time), media and video uploads, accounts, networks, posting slots, settings, login links. One `Error` type with status helpers, safe retries with idempotency keys, auto-paging as a `Stream`, videos streamed from disk.
