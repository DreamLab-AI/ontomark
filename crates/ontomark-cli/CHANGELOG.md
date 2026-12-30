# Changelog

Notable changes to the `ontomark` command. It starts here; for earlier versions
see the [releases](https://github.com/DreamLab-AI/ontomark/releases).

## 0.17.4 — 2026-12-30

- **`build --with-rvdb` now looks for the embedding service on this machine**,
  at `http://localhost:9997/v1/embeddings`. The default was a private network
  address before. If nothing else was set, the title, definition, domain,
  parents and relations of each published class were sent there. If you relied
  on it, set `--embed-endpoint` or `ONTOMARK_EMBED_ENDPOINT`. The flag still
  wins over the variable, and the variable over the default.
- A failed embedding request says how to set the endpoint, and gives the HTTP
  status or the kind of network error. It no longer repeats the URL, which can
  carry a password or a key. `--help` no longer shows the variable's value.
