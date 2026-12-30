# ontomark (command line)

`ontomark` turns a vault of Markdown notes into standard artefacts — RDF 1.1
Turtle (asserted and inferred), JSON-LD 1.1, SHACL, the NGG1 graph tiers, a
page API, search and scaffold indexes and a redacted `publish/` tree — and
gives a corpus workflow the verbs around that: validation, a quality gate,
conflict detection, graph queries, guarded edits and reversible migrations.
It is the installable form of the `ontomark-compile` crate, and a drop-in for
VisionClaw's `vault` on the verbs both have.

## Install

```bash
cargo install ontomark
```

or take the static Linux x86-64 binary from a
[GitHub release](https://github.com/DreamLab-AI/ontomark/releases):

```bash
V=0.17.4
curl -fLO https://github.com/DreamLab-AI/ontomark/releases/download/v$V/ontomark-x86_64-unknown-linux-gnu
curl -fLO https://github.com/DreamLab-AI/ontomark/releases/download/v$V/ontomark-x86_64-unknown-linux-gnu.sha256
sha256sum --check ontomark-x86_64-unknown-linux-gnu.sha256
chmod +x ontomark-x86_64-unknown-linux-gnu && ./ontomark-x86_64-unknown-linux-gnu --help
```

## Two kinds of repository

`--repo` (default: the current directory) names one of two shapes
([ADR-OM-008](../../docs/adr/ADR-OM-008-any-obsidian-vault-is-a-repository.md)):

- **A plain Obsidian vault.** Notes at the root, `.obsidian/`, `templates/`,
  `bases/` beside them, no `ontology/` folder anywhere above. The directory
  itself is the knowledge vault, there is no working vault, and the generic
  profile and the built-in vocabulary apply. Anything that needs a working
  vault (`--vault working|all`, `--scope machine`) is refused with exit 2 and
  a message naming the layout.

  ```bash
  ontomark --repo ~/Vaults/Notes validate
  ontomark --repo ~/Vaults/Notes build --out /tmp/notes-www
  ontomark --repo ~/Vaults/Notes find --query dog
  ```

- **An estate-shaped repository.** `ontology/vocabulary.yaml` beside the
  vaults the profile's `layout` places — `knowledge/` and `working/` by
  default. The nearest ancestor holding `ontology/vocabulary.yaml` is the root,
  and the estate profile is the default. `--profile generic` or `--profile
  path/to/profile.yaml` overrides it; a profile file is taken as written,
  including its `layout`.

## Vault layout

A vault is an ordinary Obsidian vault
([ADR-OM-007](../../docs/adr/ADR-OM-007-vault-root-is-the-content-root.md)):
pages at the vault root, ids are root-relative paths without `.md`, and the
furniture folders (`templates/`, `bases/`, `assets/`, `journals/`, plus a
profile's `layout.excluded`) are skipped and reported in the census and the
validation report, never silently dropped. The profile's `layout.knowledge`
and `layout.working` say where the two vault roles live under the repository
root; `"."` means the root itself. The output contract is the same whatever
the input layout: knowledge pages stage under `publish/pages/`, working pages
under `publish/working/`, and reports are keyed by role name.

Declared role roots must resolve to disjoint paths inside the repository. A linked
`journals/` directory is refused, as are linked repair scope roots. Migration
apply/rollback check resolved parents as well as content hashes before changing a
page, and their logs/originals must remain inside the repository.

Every build stamps a generation, `<prefix>@<commit>` (`+dirty` when the vault
paths had uncommitted changes), into `.generation.json`. The prefix is the
profile's pin (`visionGraph` for the estate) or the repository's directory
name, so a vault at `~/Vaults/Notes` produces `Notes@<sha>`.

## Verbs

| Command | What it does |
| --- | --- |
| `validate` | Frontmatter grammar, vocabulary agreement, link integrity, credential scan and the public gate for the selected vaults. |
| `gate --tier quick\|full` | The autonomous continuation gate: validation, and with `full` conflicts plus the OWL 2 EL classifier. |
| `conflicts` | Semantic conflict detection with a failing `--severity`. |
| `build --out DIR` | The publication build. `--scope machine` writes the machine bundle (knowledge plus the working vault's public notes as plain records, no `publish/`); `--with-rvdb` adds embedded records from the embedding service at `--embed-endpoint` (or `ONTOMARK_EMBED_ENDPOINT`; default `http://localhost:9997/v1/embeddings`); `--publish-out` stages the Markdown elsewhere; `--certificate-out DIR` also writes the RDFS derivation certificate of the published graph (`oo-cert/1`), refused with exit 2 if it does not cover the classifier's closure (ADR-OM-009). |
| `find`, `retrieve`, `tree` | Title and alias search; expansion from seed pages along declared edge types; the taxonomy tree beneath a page. |
| `edit`, `create`, `apply` | Guarded writes: a frontmatter edit with a declared blast radius, a new page from a staged file, a human-approved `kind: amend` proposal. |
| `memory` | Working-memory pages through the write engine: create, review transitions, disputes and supersession. |
| `review-binding` | Computes a content binding for a human review; never writes a stamp. |
| `ground` | Grades how much of a question the knowledge vault covers: grounded, unclear or uncovered. |
| `private-set --out FILE` | Writes the slugs, names and identifiers of every page that is not public, for a check of the rendered site. The file is private; nothing is printed. |
| `retired` | The list of retired non-public pages (`ontology/retired-pages.yaml`). |
| `repair bodies\|fences` | Logseq outliner bodies to Obsidian Markdown; unmatched code fences. |
| `migrate list\|plan\|apply\|rollback\|status` | Registry-driven, journalled, reversible corpus migrations. |
| `ingest --source <path\|url> (--target <note>\|--discover) --endpoint <url> --model <name>` | External sources to a proposal bundle (`manifest/` for `vault propose --diff`, `evidence.json` with quotes and spans). Local-only endpoint unless `ONTOMARK_JEV_ALLOW_CLOUD=1`; `--budget-calls`, `--budget-chars`, response cache, `--plan-only`. Exit 0 done, 1 endpoint failed, 2 refused. |

Every verb takes `--json`; `--vault knowledge|working|all` selects the roles
(`all` means both, everywhere). `ontomark <verb> --help` lists the flags.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success. |
| `1` | A failed check (validation errors, a failing gate or conflict) or an execution error. |
| `2` | A refusal or an invalid request: a credential on a page selected for publication, two artefacts claiming one output path, an unsatisfiable class, a definition the reasoner would not finish on, a `--scope machine` build asked for with something it cannot honour, a vault role the layout does not have, a `create`/`apply` whose guards refuse the write, or an unknown `--vault`, `--scope`, `--tier` or `--severity` value. Refusals name what they refused and write nothing. A build refused for a private name in public text, a non-boolean `public:` flag, an identity claimed by a public and a private page, `REDACTION_REFUSED`, `TURTLE_INVALID` or a context that does not match its pin exits `1`, and writes no bundle either. |

## Running in CI

**Set `ONTOMARK_CI=1` in every job of a CI service that sets none of the variables
below.** ontomark refuses some things in CI, because CI publishes and keeps logs:
`validate --show-private-names`, `build --allow-private-names-local-preview` and
`build --no-redact-private-links`. It can only tell that it is in CI from the
environment. On a service it does not know it behaves as on your own machine, and
nothing warns you.

It knows a service by any of these, whatever the value, empty included: `CI`,
`CONTINUOUS_INTEGRATION`, `BUILD_NUMBER`, `GITHUB_ACTIONS`, `GITLAB_CI`,
`BUILDKITE`, `CIRCLECI`, `JENKINS_URL`, `TEAMCITY_VERSION`, `TF_BUILD`,
`WOODPECKER`, and `ONTOMARK_CI`. A plain cron or Kubernetes job, for example, sets
none of them by itself. To see that a job is recognised, run
`ontomark validate --show-private-names` in it on a corpus without private pages:
it must stop with `does not run in CI`.

A publishing job runs `ontomark gate --vault all` and then `ontomark build`, with
none of those options. `gate` alone reads the knowledge vault only.

## What a public page publishes about a private one

Release 0.16.0 does not have the rules in this section. It has no `private-set` command, no `--publication` flag, no context pins and no Turtle parse check. `ontomark --version` prints the version you run.

What 0.16.0 does with a private page's name written as plain words:

- **Staged note pages (`publish/`):** it masks nothing. The name is published.
- **Machine outputs** (Turtle, JSON-LD, page APIs, search and scaffold indexes, OKF pages, the `api/markdown` mirror): it writes `[private]` for the exact title, label or identifier of a private or held-back page in `knowledge/`, unless a public page has the same name.
- **Not masked in machine outputs either:** that page's aliases, the names of private `working/` pages, another letter case, and text in vocabulary 3 fields such as a source's locator. Under `--scope machine` the records of `working/` pages, and only those, are also masked for the names of private `working/` pages.

0.16.0 and earlier therefore leave private page names in the text of public pages. If you have published with one of them, run `ontomark gate --vault all` from 0.17.0 on that corpus (without `--vault all` it reads the knowledge vault only).

A page is public only if no field says otherwise: `public` must be the YAML
boolean `true` wherever it appears, `visibility` must be `public` wherever it
appears, a version 3 working page must state `visibility: public`, and a page
in a held-back folder (`misc/` or `_misc/` at any depth) is never published.
Every other page is private.

`build` follows one rule for every output it writes (the staged `publish/`
pages, the `api/markdown` mirror, both page APIs, OKF, the Turtle and JSON-LD,
the search, scaffold and prose indexes, the graph tiers and the certificate):
**no output contains a reference to a private page.** Every output is built from
the same cleaned page. Free text is not rewritten, with one exception: machine
outputs mask some private names (see "Machine outputs also mask" below).

`build` reads each public page's body as a tree, with a CommonMark parser
(`pulldown-cmark`, with GFM tables, footnotes, task lists and Obsidian
wikilinks) and the WHATWG HTML tokenizer (`html5ever`) for raw HTML, never
line by line. It reads it twice: as Obsidian does, and as the public site
does (Quartz first deletes `%% … %%` comments outside fenced code, gives a
callout's title its own line and escapes the pipes of wikilinks in tables,
then finds wikilinks with its own pattern in the parsed text). A reference
either reading finds is removed from the source by byte range; every other
byte is left as written. A reference is removed, or replaced where removing
it would break the sentence:

| What you wrote in a public page | What is published |
| --- | --- |
| `[[Private Page]]`, `[[Private Page#Heading]]`, `[[Private Page#^block]]`, `[[folder/Private Page]]` | `(private link)` |
| `[[Private Page\|shown text]]` | `shown text`, or `(private link)` if it names the private page in any spelling (case, spacing and punctuation ignored) |
| `![[Private Page]]` (an embed) | nothing |
| `[text](Private%20Page.md)`, `[text][ref]`, a link split across lines, `[text](<private page IRI>)`, `[text](obsidian://open?…&file=Private%20Page)` | `text`, or `(private link)` if it is empty or names the page |
| `![alt](Private%20Page.md)` | nothing |
| `<urn:…private…>` (an autolink) | `(private link)` |
| `[[Private\tPage]]`, `[[Private Page?]]`, `[[Private Page.html]]`, `[[Private Page.MD]]`, `[x](../working/Private%20Page.html)`: any spelling the site's slugifier sends to the page | as the plain link |
| a wikilink to a private page inside code or math | as in prose (readers disagree about where code ends) |
| a link to a retired page listed in `ontology/retired-pages.yaml` | as a link to a private page |
| a private page's IRI, a retired page's, or a working page IRI (`urn:visionflow:page:…`) no public page holds, anywhere, code included: in prose, inside emphasis, after `id=`, inside another URL, percent-encoded, or with its scheme and authority in other letter case (or an IRI under it: `…#x`, `…/x`, `…?x`) | `(private link)` in place of the IRI only: the words before it and the sentence punctuation after it stay |
| a full address of a private page on your own site (`https://your.site/notes/Private-Page`; with or without `www.`, a port or a trailing dot), when the profile lists the site under `publication.site_origins` | as a link to a private page, or `(private link)` where the bare address is written |
| a link target with invisible characters in it (zero-width, bidirectional or byte-order marks) | as the same link without them |
| `[label]: Private%20Page.md` (a link definition, also in a quotation or a list, or with its destination on the next line) | the definition is removed |
| an HTML tag whose URL attribute (`href`, `src`, `xlink:href`, `srcset`, `data`, `poster`, `action`, `cite`, …; quoted, unquoted or spaced) names a private page | the same tag with that value `"#"` |
| a private page in a reference field (every vocabulary relation, `links`, `superseded-by`) | the entry is removed; an emptied key goes |
| `defines-as` naming a private page | the whole definition is removed |
| a `sources` entry citing a private page | the whole entry, and its id in `statements[].sources` |
| a `statements` or `supersedes` entry naming a private page | the whole entry |

The published text is then read again the same ways; a page that would still
carry a reference by those readings, or that leaves an HTML tag open where a
renderer reading on could complete it into one, is refused
(`REDACTION_REFUSED`, reported by `validate` too) and nothing is written.
Those readings are ontomark's model of the public readers (Quartz, the
explorer, Obsidian), and a model can be wrong: an independent review on 21 December 2026
rendered the output with the corpus's real Quartz and found three kinds of
construct the earlier model passed and Quartz linked (math, Quartz's anchor
rewrite, and its slugifier). The renderer is the specification. The check
that decides runs the real renderer on the real output: the corpus's
publishing workflow scans the rendered site for any link, index entry or
identifier of a private page and stops publication on a hit. It gets the
private names, slugs and IRIs from `ontomark private-set --out FILE`, which
writes them to a file and never prints them.

Pages that are deleted or renamed stop resolving, so a reference to one would
be published as written. List retired non-public pages in
`ontology/retired-pages.yaml` (format in `ontomark_compile::build::retired`;
it is private data and is never staged); `ontomark retired propose --from A
--to B --out FILE` drafts entries from the git history, for you to review.

Validation output names no non-public page: an issue on one reads "a
non-public page" with its vault and code. Run `ontomark validate
--show-private-names` on your own checkout to see the pages. An error on a
non-public page does not stop `build` (the page is not published and nothing
published is built from it), nor `validate --publication` or `gate
--publication`; a frontmatter that does not parse still stops everything
where the page could be published, because whether it is public cannot be
known. In a place that is never published (journals, held-back folders,
templates, dot folders) it is reported by code and count and stops nothing.

Everything else you wrote is published: a public page's title, aliases, label,
tags and file name, and every word of prose and of every free-text field (a
source's `locator` and `at`, a stamp's `via`, a summary). A private page's
**name written as plain words** is such text, so ontomark looks for it.

**`ontomark gate` fails and `ontomark build` refuses** when what a public page
publishes holds a name of a page that is not public (`PRIVATE_NAME_IN_PUBLIC_TEXT`).
A refused build exits `1` and writes nothing. `validate` warns at each line.

- **Which names.** Every identifier of the page: `title`, `aliases` (and
  `alias`), `label`, file name, slug and IRIs. The pages are private pages,
  journals (a date is not a name), retired pages, and every Markdown file the
  loader leaves out: `templates/`, `bases/`, `assets/`, the profile's own
  excluded folders and files ending `.MD`. A name that a public page also
  carries is public and is not looked for.
- **Where.** Every string of the page that is published: frontmatter, its keys
  and identifiers included, the body, and the path.
- **How it is read.** As a reader sees it. Emphasis, HTML tags and entities,
  invisible characters, repeated spaces, a line break, percent-encoding, a
  different Unicode form, and `_` or `-` between the words do not hide a name.
  In a script without spaces between words, a name inside other text counts.
- **Last, the files.** `build` reads back every file it is about to publish, the
  pages for `--publish-out` included, and refuses (`PRIVATE_NAME_IN_OUTPUT`) on
  a name that blocks and that the corpus does not allow. Two things are let
  through: the slug of a public page (its own, or made from its title for a
  link), and the slug or label the build makes from a public value that has the
  name in another letter case. The scan finds where that slug or
  label lies in the text as it is read, and lets a name through only inside it:
  a name that is partly in it, or directly beside it, is refused. Two separate,
  slower checks found no such name missed in 6,000,000 random texts; that is a
  test, not a proof. The scan is slow on a page with hundreds of slugs that are
  also the name of an HTML element, as in `<b>x</strong>`, or a link's label that
  is defined in another letter case: the build then warns, and the result is the
  same. ADR-OM-014 has the known limits.

Some names cannot block without stopping every build. They **warn**, with a
count, and do not block:

- `PRIVATE_NAME_OTHER_CASE`: a name in another letter case. A name that is also
  an ordinary word (next line) is not looked for in another letter case, so it is
  neither counted nor listed.
- `PRIVATE_NAME_COMMON_WORD`: a name that is also an ordinary word. That is a
  name of fewer than four characters or without a letter, a word of the
  vocabulary, a slug of one word, or a one-word name of a file that is no page.

`gate` and `build` print counts by number and by page, such as `name 1: 12 on
4 page(s)`, and never a name, because their output can be public (the CI log of
a public repository is). To see the names, run `ontomark validate --vault all
--show-private-names` at your own terminal. It lists every place, the warnings
included, with the private page that has the name. The option is refused when
standard output is not a terminal, and in CI. No other output of `validate` or
`gate` quotes a private page: a message or path that holds a private name or its
IRI is withheld. That covers a name in its own letter case, any private name
alone in back-quotes, and the regular English plural or singular of either (`-s`,
`-es`, `-y`/`-ies`). It does not cover other endings, irregular plurals, other
languages, or a name in another letter case in the middle of a message.
`ontomark conflicts` is a tool for the author and quotes private pages: do not
run it where its output is public.

For each name, rewrite the sentence, rename or publish the private page, or
allow the name in `ontology/allowed-private-names.yaml`:

```yaml
version: 1
key: PASTE-HERE                         # the output of: openssl rand -hex 32
allowed:
  - name: soundcheck                    # exactly this name, letter case included
    page: urn:ngm:class:soundcheck      # the private page, as --show-private-names prints it
    reason: an ordinary word
    date: 2026-12-22
```

An entry allows exactly that name, for exactly that page. A shorter private
name inside it is still checked, and a page made later with the same name needs
its own entry. The reason is for whoever reviews the list: it needs two words or
more that say something (`a public product`, not `ok` or `just a test`). An entry
without one stops both commands. This refuses filler; it cannot judge a reason.
`good reason` and `to be decided` pass, so read the list when you review it. The
list is
private data: keep it in a private repository. No build publishes it, and
messages refer to an entry by its number. The generation markers record the
number of entries and the file's SHA-256, not which names were allowed.

`key` keeps others from testing guesses at the list against that digest, and only
while nobody else knows it. Generate your own, and never copy one from a document,
a test fixture or another corpus. The example above is not a key, and a list with
it, or with a key that follows a pattern, is refused.

**Machine outputs also mask.** In every file but the staged pages, `build`
writes `[private]` for the names that release 0.16.0 masked there (see above),
and for the same names in vocabulary 3 text and inside a longer alias. This is a
second layer: names that block never get that far, so in a published bundle it
covers the names that only warn. An allowed name is not masked.

**What a passing `gate` does not prove.** It does not find a plural or other
inflection, an abbreviation, a misspelling, a translation, look-alike letters, a
name with other words between its words, or run together (`QuietLantern`), or
split over two paragraphs or table cells, the name of a folder, or a description
that names nothing. It does not block the two warnings above. It does not read
images or other attachments, or their file names. It knows a deleted page only
when `ontology/retired-pages.yaml` lists it, and it does not look in dot-folders
such as `.trash/`. For a page without an IRI, an allow entry is bound to the
path, so a new page at the same path inherits it.

**Builds that are not for publication.** Two options build in spite of the
names, to look at the result on your own machine:
`--allow-private-names-local-preview`, and `--no-redact-private-links`, which
also keeps references to private pages (a profile with `redact_private_links:
false` does the same). Every generation marker of such a build says
`"publishable": false`: the bundle's own, the one in `data/` and the one in
`publish/`. The build is refused with `--publish-out` and in CI, and `gate`
fails under such a profile.

This guards against mistakes, not against the operator: whoever edits the
marker defeats it. A publishing pipeline should refuse a bundle that has no
marker, says `"publishable": false`, or does not match the hashes its marker
lists. CI is recognised by its environment: see
[Running in CI](#running-in-ci).

Code, as the parser reads it (code spans, indented blocks and closed fenced
blocks), is published as written, except that a wikilink to a private page and
a private page's IRI are removed there too. A line that
starts with backticks but is not a fence is prose and is read like any other.
A fenced block left open to the end of the page is read as prose, since a
renderer may read its extent otherwise.

## Identifiers and URLs in the Turtle

A page's own identifiers are its `resource`, its `page_resource`, and, when it
has no `resource`, the IRI its `slug` forms with the vocabulary's namespace.
Each must be a valid IRI exactly as written (no spaces, no `[`, `]`, `<`, `>`
or other characters the IRI grammar forbids). `validate` reports one that is
not as `INVALID_IDENTITY_IRI`, naming the field and suggesting an encoded
spelling, and `build` refuses: an identifier is never rewritten, because the
rewritten one would be a different class to every consumer.

A URL a page *cites* (`sources[].resource`, a `statements` value or
`replaced-by`, a `supersedes` target) is percent-encoded into a valid IRI
instead, and refused (`INVALID_SOURCE_IRI`) only when it cannot be.

Before it writes anything, `build` parses every Turtle file it emits
(`data/ontology.ttl`, `data/history.ttl`, `data/ontology-inferred.ttl`) with a
strict parser and refuses with `TURTLE_INVALID` if one fails, so an invalid IRI
from any source, the vocabulary's own `tail_iris` included, cannot be published.

## Pinning the published contexts

A versioned JSON-LD context (`context/v3.jsonld` and the rest) must never
change its bytes once published, and its bytes depend on your vocabulary's
relation and scalar keys. Commit `ontology/contexts.sha256` (`sha256sum`
format, one `<sha256>  <output path>` per line) to pin the ones you publish;
`build` then refuses with `CONTEXT_PIN_MISMATCH` before writing anything if a
vocabulary or toolchain change would move one. Add a new context version rather
than changing a pinned one.

To make the pins binding, add `context_pins: required` at the top level of
`ontology/vocabulary.yaml`. From then on `build` also refuses, with
`CONTEXT_PINS_MISSING`, when the pin file is absent or pins nothing, so
deleting the file cannot switch the check off unnoticed, and the file must
list exactly the contexts the build writes: one it leaves out refuses with
`CONTEXT_PINS_INCOMPLETE`, one the build does not write with
`CONTEXT_PIN_MISMATCH`.

Nothing in the build can stop one commit from removing the marker and the
file together. That protection is a repository setting: a `CODEOWNERS` entry
for `ontology/vocabulary.yaml` and `ontology/contexts.sha256`, and a branch
protection rule on the default branch that requires a code owner's review.

Migration journals under `.ontomark/` keep the original bytes of migrated
pages, private ones included: keep that directory out of git and out of
publication.

## Build from source

```bash
cargo build --locked -p ontomark --release
cargo test --locked -p ontomark
```

MIT OR Apache-2.0. The root [NOTICE](../../NOTICE) records the source
relocation and relicensing grant; [upstream sources](../../docs/UPSTREAMS.md)
and [third-party notices](../../THIRD-PARTY-NOTICES.md) accompany each release.
