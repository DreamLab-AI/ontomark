//! A private page's name in public text blocks the gate unless the corpus
//! allows that exact name, and nothing says the name except a local terminal.
//! Every page name here is invented.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ALLOWED: &str = "ontology/allowed-private-names.yaml";
/// The environment variables CI services set.
const CI_VARIABLES: [&str; 12] = [
    "ONTOMARK_CI",
    "CI",
    "CONTINUOUS_INTEGRATION",
    "BUILD_NUMBER",
    "GITHUB_ACTIONS",
    "GITLAB_CI",
    "BUILDKITE",
    "CIRCLECI",
    "JENKINS_URL",
    "TEAMCITY_VERSION",
    "TF_BUILD",
    "WOODPECKER",
];

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn class(title: &str, public: bool, extra: &str, body: &str) -> String {
    format!(
        "---\ntype: Class\ntitle: {title}\npublic: {public}\nstatus: stable\nresource: urn:ngm:class:{}\n{extra}---\n{body}\n",
        title.to_lowercase().replace(' ', "-")
    )
}

/// One public page with `body`, and two private pages: `Quiet Lantern`
/// (knowledge) and `Dim Harbour` (working).
fn repo(body: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let at = |rel: &str| dir.path().join(rel);
    write(
        &at("ontology/vocabulary.yaml"),
        "version: 1\nnamespace: \"urn:ngm:class:\"\ntypes:\n  Class: { owl: \"owl:Class\", required: [resource, status] }\nrelations:\n  is-a: { owl: \"rdfs:subClassOf\" }\n",
    );
    write(
        &at("knowledge/Open Quay.md"),
        &class("Open Quay", true, "", body),
    );
    write(
        &at("knowledge/Quiet Lantern.md"),
        &class("Quiet Lantern", false, "", "x"),
    );
    write(
        &at("working/Dim Harbour.md"),
        "---\ntype: Note\npublic: false\n---\nx\n",
    );
    dir
}

fn command(repo: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_ontomark"));
    c.arg("--repo").arg(repo).args(args);
    c
}

fn run(repo: &Path, args: &[&str]) -> (i32, String) {
    said(&command(repo, args).output().unwrap())
}

fn said(o: &Output) -> (i32, String) {
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

/// Run on a pseudo-terminal (util-linux `script`), outside CI unless `ci`
/// names a variable to set.
fn on_a_terminal(repo: &Path, args: &[&str], ci: Option<&str>) -> (i32, String) {
    let quoted: Vec<String> = std::iter::once(env!("CARGO_BIN_EXE_ontomark").to_owned())
        .chain(["--repo".to_owned(), repo.display().to_string()])
        .chain(args.iter().map(|a| (*a).to_owned()))
        .map(|a| format!("'{a}'"))
        .collect();
    let mut c = Command::new("script");
    c.args(["-qec", &quoted.join(" "), "/dev/null"]);
    for v in CI_VARIABLES {
        c.env_remove(v);
    }
    if let Some(v) = ci {
        c.env(v, "true");
    }
    said(&c.output().expect("util-linux `script`"))
}

/// A list's `key`: invented, and no example or run of digits, which are refused.
fn key() -> String {
    ["1f83d9ab", "fb41bd6b", "5be0cd19", "137e2179"].concat()
}

fn allow(repo: &Path, entries: &str) {
    write(
        &repo.join(ALLOWED),
        &format!("version: 1\nkey: {}\nallowed:\n{entries}", key()),
    );
}

#[test]
fn an_unlisted_private_name_in_public_text_blocks_the_gate_and_is_not_said() {
    let repo = repo("The Quiet Lantern, the Quiet Lantern\nand Dim Harbour.");
    for args in [
        &["gate"][..],
        &["gate", "--publication"],
        &["gate", "--tier", "full", "--vault", "all", "--publication"],
        &["gate", "--json"],
    ] {
        let (code, out) = run(repo.path(), args);
        assert_eq!(code, 1, "{args:?}: {out}");
        for name in ["Quiet Lantern", "Dim Harbour"] {
            assert!(!out.contains(name), "{args:?}: {out}");
        }
    }
    let (_, out) = run(repo.path(), &["gate"]);
    assert!(out.contains("PRIVATE_NAME_IN_PUBLIC_TEXT"), "{out}");
    assert!(out.contains("name 1: 2 on 1 page(s)"), "{out}");
    assert!(out.contains("name 2: 1 on 1 page(s)"), "{out}");
    assert!(out.contains("Open Quay.md: 3"), "{out}");
}

#[test]
fn every_published_place_counts_shown_link_text_tags_and_file_names_included() {
    for (what, extra, body) in [
        ("shown text", "", "See [[Somewhere Else|Quiet Lantern]]."),
        ("a dangling target", "", "See [[Quiet Lantern guide]]."),
        ("a tag", "tags: ['topic:Quiet Lantern', 'topic:x']\n", "x"),
        ("a summary", "summary: On Quiet Lantern\n", "x"),
        ("code", "", "`Quiet Lantern`"),
        (
            "a link's address",
            "",
            "[x](https://example.org/?q=Quiet Lantern)",
        ),
    ] {
        let repo = repo("x");
        write(
            &repo.path().join("knowledge/Open Quay.md"),
            &class("Open Quay", true, extra, body),
        );
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 1, "{what}: {out}");
    }
    // The file name is in the published address, whatever the title says.
    let repo = repo("x");
    write(
        &repo.path().join("knowledge/Quiet Lantern plan.md"),
        &class("Harmless", true, "", "x"),
    );
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        !out.contains("Quiet Lantern"),
        "a page's own path can say the name: {out}"
    );
}

#[test]
fn an_allowed_name_passes_and_only_that_exact_name() {
    let repo = repo("The Quiet Lantern and Dim Harbour.");
    allow(
        repo.path(),
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a public product, date: 2026-12-22 }\n",
    );
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "the other name still blocks: {out}");
    allow(
        repo.path(),
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a public product, date: 2026-12-22 }\n  - { name: Dim Harbour, page: working/Dim Harbour, reason: a place, date: 2026-12-22 }\n",
    );
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("2 allowed name(s)"), "{out}");
    assert!(
        !out.contains("Lantern") && !out.contains("product"),
        "{out}"
    );
    allow(
        repo.path(),
        "  - { name: quiet lantern, page: 'urn:ngm:class:quiet-lantern', reason: other case, date: 2026-12-22 }\n  - { name: Dim Harbour, page: working/Dim Harbour, reason: a place, date: 2026-12-22 }\n",
    );
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("entry 1"),
        "an entry that allows nothing is reported by number: {out}"
    );
}

#[test]
fn an_allow_list_that_cannot_be_trusted_stops_the_gate_without_quoting_it() {
    for bad in [
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: ' ', date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a product }\n",
        "  - { name: Quiet Lantern, reason: a product, date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: null, date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: , date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a product, date: soon }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a product, date: 2026-13-41 }\n",
        "  - { name: ' ', page: x, reason: a product, date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a product, date: 2026-12-22, by: x }\n",
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a product, date: 2026-12-22 }\n  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a product, date: 2026-12-22 }\n",
        "  - [Quiet Lantern\n",
    ] {
        let repo = repo("x");
        allow(repo.path(), bad);
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 1, "{bad}: {out}");
        assert!(out.contains("ALLOWED_PRIVATE_NAMES_MALFORMED"), "{bad}: {out}");
        assert!(!out.contains("Quiet Lantern"), "{bad}: {out}");
    }
}

#[test]
fn other_letter_case_is_counted_as_a_warning_and_does_not_block() {
    let repo = repo("quiet lantern, QUIET LANTERN.");
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("PRIVATE_NAME_OTHER_CASE"), "{out}");
    assert!(
        out.contains("2 mention(s) of 1 name(s) on 1 page(s)"),
        "{out}"
    );
    let (code, out) = run(repo.path(), &["validate", "--json"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("PRIVATE_NAME_OTHER_CASE"), "{out}");
    assert!(!out.to_lowercase().contains("quiet lantern"), "{out}");
}

/// Only a value that is one URN or DID is spared the other-letter-case warning:
/// an identifier is lower case by rule. Text and tags with a colon are not.
#[test]
fn only_a_single_urn_or_did_is_read_as_an_identifier() {
    for (extra, counted) in [
        ("tags: ['See: quiet lantern']\n", true),
        ("tags: ['topic:quiet_lantern']\n", true),
        ("tags: ['urn:x:1 quiet lantern']\n", true),
        ("tags: ['urn:x:quiet_lantern']\n", false),
        ("tags: ['did:x:quiet_lantern']\n", false),
    ] {
        let repo = repo("x");
        write(
            &repo.path().join("knowledge/Open Quay.md"),
            &class("Open Quay", true, extra, "x"),
        );
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 0, "{extra}: {out}");
        assert_eq!(
            out.contains("1 mention(s) of 1 name(s) on 1 page(s)"),
            counted,
            "{extra}: {out}"
        );
    }
    let repo = repo("x");
    write(
        &repo.path().join("knowledge/Open Quay.md"),
        &class("Open Quay", true, "tags: ['urn:x:Quiet_Lantern']\n", "x"),
    );
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "its own letter case blocks there too: {out}");
}

#[test]
fn names_are_shown_on_a_local_terminal_only() {
    let repo = repo("The Quiet Lantern.");
    for args in [
        &["validate", "--show-private-names"][..],
        &["validate", "--show-private-names", "--json"],
    ] {
        let (code, out) = run(repo.path(), args);
        assert_ne!(code, 0, "{out}");
        assert!(out.contains("PRIVATE_NAMES_REFUSED"), "{out}");
        assert!(!out.contains("Quiet Lantern"), "{out}");
        for v in CI_VARIABLES {
            let (code, out) = on_a_terminal(repo.path(), args, Some(v));
            assert_ne!(code, 0, "{v}: {out}");
            assert!(out.contains("PRIVATE_NAMES_REFUSED"), "{v}: {out}");
            assert!(!out.contains("Quiet Lantern"), "{v}: {out}");
        }
    }
    let (code, out) = on_a_terminal(repo.path(), &["validate", "--show-private-names"], None);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("[1] Open Quay.md:8: Quiet Lantern"), "{out}");
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// The adversarial corpus with every private name it writes in public text
/// allowed. No published file, and nothing any command prints, holds a word
/// of the list; and the list changes no published byte.
#[test]
fn the_allow_list_is_never_published_or_printed() {
    let vault = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/adversarial/vault");
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    let mut sources = Vec::new();
    files(&vault, &mut sources);
    for f in &sources {
        let to = repo.join(f.strip_prefix(&vault).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(f, to).unwrap();
    }
    let list = std::fs::read_to_string(repo.join(ALLOWED)).unwrap();
    let gate = ["gate", "--tier", "full", "--vault", "all", "--publication"];
    // With the first entry alone, the other names block the gate and the build.
    let first = &list[..list.find("  - { name: AI").unwrap()];
    write(&repo.join(ALLOWED), first);
    let (code, blocked) = run(&repo, &gate);
    assert_eq!(code, 1, "one allowed name of several: {blocked}");
    assert!(blocked.contains("1 allowed name(s)"), "{blocked}");
    let mut printed = blocked;
    for scope in [&["--vault", "all"][..], &["--scope", "machine"]] {
        let to = dir.path().join("refused");
        let (code, text) = run(
            &repo,
            &[&["build", "--out", to.to_str().unwrap()], scope].concat(),
        );
        assert_eq!(code, 1, "{text}");
        assert!(!to.exists(), "{scope:?} wrote a bundle");
        printed.push_str(&text);
    }
    write(&repo.join(ALLOWED), &list);
    let (code, passed) = run(&repo, &gate);
    assert_eq!(code, 0, "{passed}");
    printed.push_str(&passed);

    let build = |out: &str, scope: &[&str], extra: &[&str]| {
        let to = dir.path().join(out);
        let mut args = vec!["build", "--with-markdown-mirror", "--stats", "--out"];
        let shown = to.display().to_string();
        args.push(&shown);
        args.extend(["--generated-at", "2026-12-20T00:00:00+00:00"]);
        args.extend([
            "--source-commit",
            "0000000000000000000000000000000000000000",
        ]);
        args.extend(scope);
        args.extend(extra);
        let mut c = command(&repo, &args);
        for v in CI_VARIABLES {
            c.env_remove(v);
        }
        let (code, text) = said(&c.output().unwrap());
        assert_eq!(code, 0, "{text}");
        let mut found = Vec::new();
        files(&to, &mut found);
        found.sort();
        let read: Vec<(PathBuf, Vec<u8>)> = found
            .iter()
            .map(|f| {
                (
                    f.strip_prefix(&to).unwrap().to_owned(),
                    std::fs::read(f).unwrap(),
                )
            })
            .collect();
        (read, text)
    };
    let set = dir.path().join("set.json");
    for args in [
        &["validate", "--vault", "all"][..],
        &["validate", "--vault", "all", "--json", "--publication"],
        &["gate", "--vault", "all", "--json"],
        &["conflicts", "--vault", "all", "--json"],
        &[
            "private-set",
            "--vault",
            "all",
            "--out",
            set.to_str().unwrap(),
        ],
    ] {
        printed.push_str(&run(&repo, args).1);
    }
    let mut published = Vec::new();
    for (out, scope) in [
        ("p", &["--vault", "all"][..]),
        ("m", &["--scope", "machine"]),
    ] {
        let (with, text) = build(out, scope, &[]);
        printed.push_str(&text);
        assert!(with.len() > 20, "{out}: {} files", with.len());
        published.push((out, scope, with));
    }
    for word in [
        "quayside-ledger",
        "allowed-private-names.yaml:",
        "2026-12-24",
    ] {
        for (_, _, tree) in &published {
            for (path, bytes) in tree {
                assert!(
                    !String::from_utf8_lossy(bytes).contains(word),
                    "{word} in {}",
                    path.display()
                );
            }
        }
        assert!(!printed.contains(word), "{word} printed:\n{printed}");
    }
    // The gate says no allowed name either.
    let (_, passed_json) = run(&repo, &["gate", "--vault", "all", "--json"]);
    for name in [
        "Hidden Prototype",
        "Shadow Model",
        "Private Diary",
        "soundcheck",
    ] {
        assert!(
            !passed.contains(name) && !passed_json.contains(name),
            "{name}"
        );
    }
    // Without the list only a local preview builds. It differs in its markers,
    // and in machine files that mask the names.
    std::fs::remove_file(repo.join(ALLOWED)).unwrap();
    for (out, scope, with) in published {
        std::fs::remove_dir_all(dir.path().join(out)).unwrap();
        let (without, _) = build(out, scope, &[PREVIEW]);
        for (path, a) in &with {
            // A mirror file is named by the title, which is masked too.
            let Some((_, b)) = without.iter().find(|(p, _)| p == path) else {
                assert!(
                    path.starts_with("api/markdown"),
                    "{out}: {}",
                    path.display()
                );
                continue;
            };
            let masked = String::from_utf8_lossy(b).contains("[private]");
            let differs =
                path.ends_with(".generation.json") || (masked && !path.starts_with("publish"));
            // It gives the size of the graph file, whose labels are masked.
            if path.ends_with("data/graph/stats.json") {
                continue;
            }
            assert_eq!(a == b, !differs, "{out}: {}", path.display());
        }
    }
}

const PREVIEW: &str = "--allow-private-names-local-preview";

/// `build` runs the gate's check itself, in every scope and mode, for a user
/// who never runs `gate`.
#[test]
fn a_build_refuses_an_unlisted_private_name_and_writes_nothing() {
    let repo = repo("The Quiet Lantern and Dim Harbour.");
    let out = repo.path().join("out");
    let base = ["build", "--out", out.to_str().unwrap()];
    for extra in [&[][..], &["--vault", "all"], &["--scope", "machine"]] {
        let (code, text) = run(repo.path(), &[&base, extra].concat());
        assert_eq!(code, 1, "{extra:?}: {text}");
        assert!(
            text.contains("PRIVATE_NAME_IN_PUBLIC_TEXT"),
            "{extra:?}: {text}"
        );
        assert!(text.contains("name 2: 1 on 1 page(s)"), "{extra:?}: {text}");
        assert!(!text.contains("Quiet Lantern"), "{extra:?}: {text}");
        assert!(!text.contains("Dim Harbour"), "{extra:?}: {text}");
        assert!(!out.exists(), "{extra:?} wrote a bundle");
    }
    allow(
        repo.path(),
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a product, date: 2026-12-22 }\n  - { name: Dim Harbour, page: working/Dim Harbour, reason: a place, date: 2026-12-22 }\n",
    );
    let (code, text) = run(repo.path(), &base);
    assert_eq!(code, 0, "{text}");
    for marker in [".generation.json", "data/.generation.json"] {
        let marker = std::fs::read_to_string(out.join(marker)).unwrap();
        assert!(!marker.contains("publishable"), "{marker}");
    }
    allow(repo.path(), "  - { name: Quiet Lantern }\n");
    let (code, text) = run(repo.path(), &base);
    assert_eq!(code, 1, "a malformed list: {text}");
    assert!(text.contains("ALLOWED_PRIVATE_NAMES_MALFORMED"), "{text}");
}

#[test]
fn a_plain_vault_is_checked_too() {
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("Open.md"),
        "---\npublic: true\n---\nOn Quiet Lantern.\n",
    );
    write(&dir.path().join("Quiet Lantern.md"), "x\n");
    let out = dir.path().join("out");
    let (code, text) = run(dir.path(), &["build", "--out", out.to_str().unwrap()]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("PRIVATE_NAME_IN_PUBLIC_TEXT"), "{text}");
}

/// Run outside CI, whatever this test runs in.
fn locally(repo: &Path, args: &[&str]) -> (i32, String) {
    let mut c = command(repo, args);
    for v in CI_VARIABLES {
        c.env_remove(v);
    }
    said(&c.output().unwrap())
}

const NO_REDACTION: &str = "--no-redact-private-links";

/// A build that must not be published, whichever of the three ways asks for
/// it, says so in every marker, and is refused in CI and with `--publish-out`.
#[test]
fn a_build_that_must_not_be_published_is_marked_and_refused_where_it_could_be() {
    let repo = repo("The Quiet Lantern, [[Quiet Lantern]].");
    let profile = repo.path().join("profile.yaml");
    write(
        &profile,
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles/estate/profile.yaml"),
        )
        .unwrap()
        .replace("redact_private_links: true", "redact_private_links: false"),
    );
    let profile = profile.to_str().unwrap();
    let out = repo.path().join("out");
    let staged = repo.path().join("staged");
    let base = ["build", "--out", out.to_str().unwrap()];
    for how in [&[PREVIEW][..], &[NO_REDACTION], &["--profile", profile]] {
        let args = [&base, how].concat();
        let (code, text) = locally(repo.path(), &args);
        assert_eq!(code, 0, "{how:?}: {text}");
        assert!(text.contains("NOT PUBLISHABLE"), "{how:?}: {text}");
        assert!(!text.contains("Quiet Lantern"), "{how:?}: {text}");
        for marker in [
            ".generation.json",
            "data/.generation.json",
            "publish/.generation.json",
        ] {
            let marker = std::fs::read_to_string(out.join(marker)).unwrap();
            assert!(
                marker.contains("\"publishable\": false"),
                "{how:?}: {marker}"
            );
        }
        std::fs::remove_dir_all(&out).unwrap();
        let (code, text) = locally(
            repo.path(),
            &[&args[..], &["--publish-out", staged.to_str().unwrap()]].concat(),
        );
        assert_ne!(code, 0, "{how:?}: {text}");
        assert!(text.contains("NOT_PUBLISHABLE"), "{how:?}: {text}");
        for v in CI_VARIABLES {
            let mut c = command(repo.path(), &args);
            for other in CI_VARIABLES {
                c.env_remove(other);
            }
            let (code, text) = said(&c.env(v, "true").output().unwrap());
            assert_ne!(code, 0, "{how:?} {v}: {text}");
            assert!(text.contains("NOT_PUBLISHABLE"), "{how:?} {v}: {text}");
        }
        assert!(!out.exists() && !staged.exists(), "{how:?}");
    }
    let (code, text) = run(repo.path(), &["gate", "--profile", profile]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("REDACTION_OFF"), "{text}");
}

/// The staged pages carry their own marker, wherever they are written.
#[test]
fn the_staged_pages_have_a_marker_that_lists_them() {
    let repo = repo("x");
    let out = repo.path().join("out");
    let staged = repo.path().join("staged");
    let base = ["build", "--out", out.to_str().unwrap()];
    for (extra, at) in [
        (vec![], out.join("publish")),
        (
            vec!["--publish-out", staged.to_str().unwrap()],
            staged.clone(),
        ),
    ] {
        let (code, text) = run(repo.path(), &[&base[..], &extra].concat());
        assert_eq!(code, 0, "{text}");
        let marker: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(at.join(".generation.json")).unwrap())
                .unwrap();
        let mut listed: Vec<&str> = marker["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["name"].as_str().unwrap())
            .collect();
        listed.sort_unstable();
        let mut there = Vec::new();
        files(&at, &mut there);
        let mut there: Vec<String> = there
            .iter()
            .map(|f| f.strip_prefix(&at).unwrap().display().to_string())
            .filter(|f| f != ".generation.json")
            .collect();
        there.sort();
        assert_eq!(listed, there);
        assert!(marker.get("publishable").is_none() && marker.get("allow_list").is_none());
        let root = std::fs::read_to_string(out.join(".generation.json")).unwrap();
        assert!(root.contains("\"publish/.generation.json\""), "{root}");
    }
}

/// A private page whose file name, title, label, slug, aliases and IRIs all
/// differ, and two whose names are a short word and a vocabulary word.
fn many_names(body: &str) -> tempfile::TempDir {
    let repo = repo(body);
    let at = |rel: &str| repo.path().join(rel);
    let vocabulary = std::fs::read_to_string(at("ontology/vocabulary.yaml")).unwrap();
    write(
        &at("ontology/vocabulary.yaml"),
        &format!("{vocabulary}scalars:\n  status: {{ type: text, enum: [draft, stable] }}\n  label: {{ type: text }}\n  alias: {{ type: text }}\n"),
    );
    write(
        &at("knowledge/Copper Finch.md"),
        "---\ntype: Class\npublic: false\nstatus: stable\ntitle: Velvet Anvil\nlabel: Marble Otter\nslug: amber-sluice\naliases: [Willow Gasket]\nalias: Cobalt Thimble\nresource: urn:ngm:class:pewter-gantry\n---\nx\n",
    );
    for (file, title) in [("zz-one", "Zog"), ("zz-two", "stable")] {
        write(
            &at(&format!("knowledge/{file}.md")),
            &format!("---\ntype: Class\npublic: false\nstatus: draft\ntitle: {title}\nresource: urn:ngm:class:{file}\n---\nx\n"),
        );
    }
    repo
}

/// Every name in it blocks, wherever a public page writes it.
#[test]
fn every_identifier_of_a_private_page_is_checked() {
    for name in [
        "Velvet Anvil",
        "Copper Finch",
        "Marble Otter",
        "amber-sluice",
        "Willow Gasket",
        "Cobalt Thimble",
    ] {
        for (what, extra, body) in [
            ("prose", String::new(), format!("On {name} here.")),
            ("a key", format!("notes: {{ '{name}': x }}\n"), "x".into()),
            (
                "a nested value",
                format!("notes: [{{ a: ['see {name}'] }}]\n"),
                "x".into(),
            ),
            (
                "an identifier",
                format!("see: 'urn:example:{name}'\n"),
                "x".into(),
            ),
        ] {
            let repo = many_names("x");
            write(
                &repo.path().join("knowledge/Open Quay.md"),
                &class("Open Quay", true, &extra, &body),
            );
            let (code, out) = run(repo.path(), &["gate"]);
            assert_eq!(code, 1, "{name} in {what}: {out}");
            assert!(out.contains("PRIVATE_NAME_IN_PUBLIC_TEXT"), "{name}: {out}");
            assert!(!out.contains(name), "{out}");
        }
    }
    // The page's IRI is a reference, so it is removed and does not block.
    let repo = many_names("On urn:ngm:class:pewter-gantry here.");
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 0, "{out}");
}

/// A short name and a vocabulary word cannot block without stopping every
/// build: they warn with a count, a local terminal lists them, and machine
/// outputs mask them.
#[test]
fn a_short_or_ordinary_name_warns_is_listed_and_is_masked() {
    let repo = many_names("The Zog is stable, and a Zog again.");
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("PRIVATE_NAME_COMMON_WORD"), "{out}");
    assert!(
        out.contains("3 mention(s) of 2 name(s) on 1 page(s)"),
        "{out}"
    );
    assert!(!out.contains("Zog"), "{out}");
    let (_, out) = run(repo.path(), &["validate", "--json"]);
    assert!(out.contains("PRIVATE_NAME_COMMON_WORD"), "{out}");
    assert!(!out.contains("Zog"), "{out}");
    let (code, out) = on_a_terminal(repo.path(), &["validate", "--show-private-names"], None);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("[ordinary word] Open Quay.md:8: Zog"), "{out}");
    assert!(
        out.contains("[ordinary word] Open Quay.md:8: stable"),
        "{out}"
    );
    let to = repo.path().join("out");
    let (code, text) = run(repo.path(), &["build", "--out", to.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("PRIVATE_NAME_COMMON_WORD"), "{text}");
    assert_eq!(holding(&to, "Zog"), Vec::<String>::new());
}

/// Four characters is long enough to block, and three is not.
#[test]
fn a_name_of_four_characters_blocks() {
    for (name, code) in [("Zogu", 1), ("Zog", 0), ("Q1 7", 1), ("2026", 0)] {
        let repo = repo(&format!("On {name} here."));
        write(
            &repo.path().join("knowledge/zz.md"),
            &class(&format!("'{name}'"), false, "", "x"),
        );
        let (got, out) = run(repo.path(), &["gate", "--publication"]);
        assert_eq!(got, code, "{name}: {out}");
    }
}

/// The files below `out` that hold `word`, less the staged pages.
fn holding(out: &Path, word: &str) -> Vec<String> {
    let mut all = Vec::new();
    files(out, &mut all);
    all.iter()
        .filter(|f| !f.starts_with(out.join("publish")))
        .filter(|f| String::from_utf8_lossy(&std::fs::read(f).unwrap()).contains(word))
        .map(|f| f.display().to_string())
        .collect()
}

/// Release 0.16.0 masked these in every machine file. A build that the check
/// does not refuse (here, a preview) must mask them still.
#[test]
fn machine_outputs_mask_what_release_0_16_0_masked() {
    let names = [
        "Velvet Anvil",
        "Copper Finch",
        "Marble Otter",
        "amber-sluice",
        "Zog",
    ];
    let repo = many_names(&format!("On {}; it is stable.", names.join(", ")));
    for scope in [&[][..], &["--scope", "machine"]] {
        let out = repo.path().join("out");
        let args = [
            &[
                "build",
                PREVIEW,
                "--with-markdown-mirror",
                "--out",
                out.to_str().unwrap(),
            ][..],
            scope,
        ]
        .concat();
        let (code, text) = locally(repo.path(), &args);
        assert_eq!(code, 0, "{text}");
        for name in names {
            assert_eq!(
                holding(&out, name),
                Vec::<String>::new(),
                "{name} {scope:?}"
            );
        }
        assert!(!holding(&out, "[private]").is_empty(), "{scope:?}");
    }
}

/// Markup, entities, spacing and invisible characters do not hide a name.
#[test]
fn a_name_is_found_as_a_reader_sees_it() {
    for body in [
        "_Quiet Lantern_",
        "__Quiet Lantern__",
        "**Quiet** Lantern",
        "Quiet *Lantern*",
        "Quiet <b>Lantern</b>",
        "Quiet&nbsp;Lantern",
        "Qu&#105;et Lantern",
        "Quiet  Lantern",
        "Quiet\u{a0}Lantern",
        "Quiet\nLantern",
        "Qui\u{ad}et Lan\u{200b}tern",
        "\u{ff31}uiet Lantern",
        "\u{79c1}\u{306e}Quiet Lantern\u{3067}\u{3059}",
        "Quiet_Lantern",
        "[x](https://example.org/Quiet%20Lantern)",
        "![x](Quiet-Lantern.png)",
        "Quiet %%note%%Lantern",
        "==Quiet== Lantern",
        "<!-- Quiet Lantern -->",
        "x[^Quiet-Lantern]\n\n[^Quiet-Lantern]: y",
    ] {
        let repo = repo(body);
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 1, "{body:?}: {out}");
        assert!(
            out.contains("PRIVATE_NAME_IN_PUBLIC_TEXT"),
            "{body:?}: {out}"
        );
    }
    for body in [
        "Quiet\n\nLantern",
        "- Quiet\n- Lantern",
        "Quiet. Lantern",
        "Quiet Lanterns",
    ] {
        let repo = repo(body);
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 0, "{body:?}: {out}");
    }
}

/// The last step of a build reads the files it wrote. Here the name comes from
/// the repository's folder, through the generation id, and from no page.
#[test]
fn a_name_that_reaches_a_file_from_outside_the_pages_stops_the_build() {
    let made = repo("x");
    let root = made.path().join("Quiet Lantern");
    for part in ["knowledge", "working", "ontology"] {
        std::fs::create_dir_all(&root).unwrap();
        std::fs::rename(made.path().join(part), root.join(part)).unwrap();
    }
    let out = made.path().join("out");
    let (code, text) = run(&root, &["gate"]);
    assert_eq!(code, 0, "{text}");
    let args = [
        "--profile",
        "generic",
        "build",
        "--out",
        out.to_str().unwrap(),
    ];
    let (code, text) = run(&root, &args);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("PRIVATE_NAME_IN_OUTPUT"), "{text}");
    assert!(text.contains(".generation.json"), "{text}");
    assert!(!text.contains("PRIVATE_NAME_IN_PUBLIC_TEXT"), "{text}");
    assert!(!out.exists(), "a refused build wrote a bundle");
    let left: Vec<_> = std::fs::read_dir(made.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "a refused build left its staging: {left:?}");
}

/// No output of `validate` quotes a private page, in any format.
#[test]
fn validate_withholds_a_quoted_link_target_and_title() {
    let repo = repo("x");
    write(
        &repo.path().join("knowledge/Open Quay.md"),
        &class("Open Quay", true, "is-a: ['[[Quiet Lantern]]']\n", "x"),
    );
    for args in [
        &["validate"][..],
        &["validate", "--json"],
        &["validate", "--vault", "all", "--json"],
        &["validate", "--publication", "--strict", "--json"],
    ] {
        let (_, out) = run(repo.path(), args);
        assert!(!out.contains("Quiet Lantern"), "{args:?}: {out}");
    }
    let (_, out) = run(repo.path(), &["validate", "--json"]);
    assert!(out.contains("PUBLIC_LINKS_PRIVATE"), "{out}");
    let (_, out) = on_a_terminal(
        repo.path(),
        &["validate", "--show-private-names", "--json"],
        None,
    );
    assert!(out.contains("links to private `Quiet Lantern`"), "{out}");
}

/// Every file the walk can see as a page is known to the check.
#[test]
fn pages_outside_the_corpus_are_private_too() {
    for (file, text) in [
        ("knowledge/templates/Velvet Anvil.md", "x\n"),
        ("knowledge/bases/Velvet Anvil.md", "---\npublic: true\n---\nx\n"),
        ("knowledge/assets/b.md", "---\ntitle: Velvet Anvil\n---\nx\n"),
        ("knowledge/Velvet Anvil.MD", "x\n"),
        ("knowledge/c.Md", "---\ntitle: Velvet Anvil\npublic: true\n---\nx\n"),
        ("working/journals/Velvet Anvil.md", "x\n"),
        (
            "working/journals/2026-12-01.md",
            "---\naliases: [Velvet Anvil]\n---\nx\n",
        ),
        (
            "ontology/retired-pages.yaml",
            "version: 1\nretired:\n  - name: Velvet Anvil\n    vault: knowledge\n    retired: 2026-12-01\n",
        ),
        (
            "ontology/retired-pages.yaml",
            "version: 1\nretired:\n  - name: Other\n    aliases: [Velvet Anvil]\n    vault: working\n    retired: 2026-12-01\n",
        ),
    ] {
        let repo = repo("On Velvet Anvil, 2026-12-01.");
        write(&repo.path().join(file), text);
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 1, "{file}: {out}");
        assert!(out.contains("name 1: 1 on 1 page(s)"), "{file}: {out}");
        assert!(!out.contains("name 2"), "{file}: {out}");
        assert!(!out.contains("Velvet Anvil"), "{file}: {out}");
        let to = repo.path().join("out");
        let (code, text) = run(repo.path(), &["build", "--out", to.to_str().unwrap()]);
        assert_eq!(code, 1, "{file}: {text}");
    }
}

#[test]
fn an_allowed_name_does_not_allow_a_shorter_private_name_inside_it() {
    let repo = repo("The Quiet Lantern Works.");
    write(
        &repo.path().join("knowledge/Quiet Lantern Works.md"),
        &class("Quiet Lantern Works", false, "", "x"),
    );
    let long = "  - { name: Quiet Lantern Works, page: 'urn:ngm:class:quiet-lantern-works', reason: a firm, date: 2026-12-22 }\n";
    allow(repo.path(), long);
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("name 1: 1 on 1 page(s)"), "{out}");
    allow(
        repo.path(),
        &format!("{long}  - {{ name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a lamp, date: 2026-12-22 }}\n"),
    );
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn other_letter_case_is_listed_on_a_local_terminal() {
    let repo = repo("x\nA quiet lantern.");
    let (code, out) = on_a_terminal(repo.path(), &["validate", "--show-private-names"], None);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("[other letter case] Open Quay.md:9: quiet lantern (private page: urn:ngm:class:quiet-lantern)"),
        "{out}"
    );
}

/// An entry is for one page: a second private page with the same name is not
/// covered by it, and the marker says which list was used.
#[test]
fn an_entry_allows_its_own_page_and_the_marker_records_the_list() {
    let repo = repo("The Quiet Lantern.");
    allow(
        repo.path(),
        "  - { name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a lamp, date: 2026-12-22 }\n",
    );
    let out = repo.path().join("out");
    let build = ["build", "--out", out.to_str().unwrap()];
    let (code, text) = run(repo.path(), &build);
    assert_eq!(code, 0, "{text}");
    let list = std::fs::read(repo.path().join(ALLOWED)).unwrap();
    let digest = ontomark_compile::build::generation::Artifact::of("x", &list).sha256;
    for marker in [
        ".generation.json",
        "data/.generation.json",
        "publish/.generation.json",
    ] {
        let marker: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(out.join(marker)).unwrap()).unwrap();
        assert_eq!(marker["allow_list"]["entries"], 1);
        assert_eq!(marker["allow_list"]["sha256"], digest.as_str());
        assert!(marker.get("publishable").is_none(), "{marker}");
    }
    write(
        &repo.path().join("working/notes/Quiet Lantern.md"),
        "---\ntype: Note\npublic: false\n---\nx\n",
    );
    let (code, text) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "a later page with the name: {text}");
    let (code, _) = run(repo.path(), &build);
    assert_eq!(code, 1);
}

#[test]
fn a_list_that_cannot_be_read_stops_the_gate_and_the_build() {
    let repo = repo("x");
    std::fs::create_dir_all(repo.path().join(ALLOWED)).unwrap();
    let out = repo.path().join("out");
    for args in [&["gate"][..], &["build", "--out", out.to_str().unwrap()]] {
        let (code, text) = run(repo.path(), args);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("ALLOWED_PRIVATE_NAMES_UNREADABLE"), "{text}");
    }
    let repo = repo_with_version_2();
    let (code, text) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "{text}");
}

fn repo_with_version_2() -> tempfile::TempDir {
    let repo = repo("x");
    write(&repo.path().join(ALLOWED), "version: 2\nallowed: []\n");
    repo
}

/// A mention in another letter case is a warning. It must not take the exact
/// name out of the last check of the written files.
#[test]
fn a_mention_in_another_case_does_not_hide_the_exact_name_from_the_last_check() {
    for (body, tags) in [
        ("The quiet lantern.", ""),
        ("QUIET LANTERN", ""),
        ("x", "tags: ['quiet lantern']\n"),
    ] {
        let made = repo(body);
        write(
            &made.path().join("knowledge/Open Quay.md"),
            &class("Open Quay", true, tags, body),
        );
        let root = made.path().join("Quiet Lantern");
        std::fs::create_dir_all(&root).unwrap();
        for part in ["knowledge", "working", "ontology"] {
            std::fs::rename(made.path().join(part), root.join(part)).unwrap();
        }
        let out = made.path().join("out");
        let args = ["--profile", "generic", "build", "--out"];
        let (code, text) = run(&root, &[&args[..], &[out.to_str().unwrap()]].concat());
        assert_eq!(code, 1, "{body:?} {tags:?}: {text}");
        assert!(text.contains("PRIVATE_NAME_IN_OUTPUT"), "{text}");
        assert!(!out.exists(), "a refused build wrote a bundle");
    }
}

/// The build writes slugs and one label in letter cases of its own. Where the
/// public text already has the name in another case, that is no new finding.
#[test]
fn a_slug_made_from_a_name_in_another_case_does_not_stop_the_build() {
    let repo = repo("x");
    write(
        &repo.path().join("knowledge/copper wharf.md"),
        "---\ntype: Class\ntitle: copper wharf\nslug: cw-one\npublic: false\nstatus: stable\nresource: urn:ngm:class:cw-one\n---\nx\n",
    );
    write(
        &repo.path().join("working/Copper Wharf Festival.md"),
        "---\ntype: Class\npublic: true\nvisibility: public\nstatus: stable\nresource: urn:ngm:class:cwf\n---\nx\n",
    );
    let out = repo.path().join("out");
    let (code, text) = run(
        repo.path(),
        &[
            "build",
            "--scope",
            "machine",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{text}");
    assert!(!holding(&out, "copper-wharf-festival").is_empty());
}

/// A public page's own title is no mention, but its slug is written too, and
/// can be the exact name of a private page.
#[test]
fn the_slug_of_a_public_page_may_be_a_private_file_name() {
    let repo = repo("Beside [[Copperwharf]].");
    write(
        &repo.path().join("knowledge/Copperwharf.md"),
        &class("Copperwharf", true, "", "x").replace("class:copperwharf", "class:c-one"),
    );
    write(
        &repo.path().join("working/copperwharf.md"),
        "---\ntype: Note\npublic: false\n---\nx\n",
    );
    for scope in [
        &[][..],
        &["--scope", "machine"],
        &["--with-markdown-mirror"],
    ] {
        let out = repo.path().join(format!("out{}", scope.len()));
        let args = ["build", "--out", out.to_str().unwrap()];
        let (code, text) = run(repo.path(), &[&args[..], scope].concat());
        assert_eq!(code, 0, "{scope:?}: {text}");
        assert!(!holding(&out, "copperwharf").is_empty());
    }
}

/// A link is written with a slug made from the title it names, whatever slug the
/// public page declares. A private page with the same title can have that slug.
#[test]
fn the_slug_of_a_link_to_a_public_page_may_be_a_private_slug() {
    let repo = repo("Beside [[Copper Wharf]].");
    let public = class("Copper Wharf", true, "slug: cw-one\n", "x")
        .replace("class:copper-wharf", "class:c-one");
    write(&repo.path().join("knowledge/Copper Wharf.md"), &public);
    write(
        &repo.path().join("working/Copper Wharf.md"),
        "---\ntype: Note\npublic: false\n---\nx\n",
    );
    for scope in [
        &[][..],
        &["--scope", "machine"],
        &["--with-markdown-mirror"],
    ] {
        let out = repo.path().join(format!("out{}", scope.len()));
        let args = ["build", "--out", out.to_str().unwrap()];
        let (code, text) = run(repo.path(), &[&args[..], scope].concat());
        assert_eq!(code, 0, "{scope:?}: {text}");
        assert!(!holding(&out, "copper-wharf").is_empty());
    }
}

/// The staged pages of `--publish-out` are written apart from the bundle, and
/// are checked too. The site's own home page holds words that no page wrote.
#[test]
fn the_pages_for_publish_out_are_checked_as_written() {
    let repo = repo("x");
    write(
        &repo.path().join("knowledge/Published Corpus.md"),
        &class("Published Corpus", false, "", "x"),
    );
    let (out, pages) = (repo.path().join("out"), repo.path().join("site"));
    let args = ["build", "--out", out.to_str().unwrap()];
    let (code, text) = run(
        repo.path(),
        &[&args[..], &["--publish-out", pages.to_str().unwrap()]].concat(),
    );
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("PRIVATE_NAME_IN_OUTPUT"), "{text}");
    assert!(text.contains("index.md"), "{text}");
    assert!(!out.exists() && !pages.exists(), "something was written");
}

/// Plurals of a private name are withheld wherever the name is, and so is a
/// public page's path that holds either.
#[test]
fn plurals_and_paths_are_withheld_by_every_verb() {
    for (target, file) in [
        ("Quiet Lanterns", "Quiet Lantern Talks"),
        ("quiet lanterns", "The Quiet Lanterns Show"),
        ("Dim Harbours", "On Dim Harbours"),
    ] {
        let repo = repo("x");
        write(
            &repo.path().join(format!("knowledge/{file}.md")),
            &format!(
                "---\ntype: Class\ntitle: Open Talks\npublic: true\nstatus: stable\nresource: urn:ngm:class:open-talks\nis-a: ['[[{target}]]']\nodd-key: 1\n---\nx\n"
            ),
        );
        for args in [
            &["validate", "--vault", "all"][..],
            &["validate", "--vault", "all", "--json"],
            &["validate", "--publication", "--strict", "--json"],
            &["gate", "--vault", "all"],
            &["gate", "--vault", "all", "--json"],
            &["gate", "--tier", "full", "--publication", "--json"],
        ] {
            let (_, out) = run(repo.path(), args);
            let low = out.to_lowercase();
            assert!(
                !low.contains("quiet lantern") && !low.contains("dim harbour"),
                "{target} {file} {args:?}: {out}"
            );
        }
        let (_, out) = run(repo.path(), &["validate", "--json"]);
        assert!(
            out.contains("a public page whose path holds"),
            "{file}: {out}"
        );
        let (_, out) = on_a_terminal(
            repo.path(),
            &["validate", "--show-private-names", "--json"],
            None,
        );
        assert!(out.contains(target), "{out}");
    }
}

/// `gate` runs in CI, where its output can be public: what its other checks
/// quote is withheld too.
#[test]
fn the_gate_withholds_a_private_page_that_another_check_quotes() {
    let repo = repo("x");
    for (a, b) in [("Quiet Lantern", "Beacon"), ("Beacon", "Quiet Lantern")] {
        write(
            &repo.path().join(format!("knowledge/{a}.md")),
            &class(a, false, &format!("is-a: ['[[{b}]]']\n"), "x"),
        );
    }
    for extra in [&[][..], &["--json"]] {
        let args = [&["gate", "--tier", "full", "--publication"], extra].concat();
        let (code, out) = run(repo.path(), &args);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("conflicts"), "{out}");
        let low = out.to_lowercase();
        assert!(
            !low.contains("quiet-lantern") && !low.contains("beacon"),
            "{out}"
        );
    }
}

/// A reason is read by whoever reviews the list, so a filler is none; and a
/// key that is printed anywhere lets others test guesses at the list.
#[test]
fn a_filler_reason_and_a_known_key_stop_the_gate() {
    let entry = |reason: &str| {
        format!("  - {{ name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: '{reason}', date: 2026-12-22 }}\n")
    };
    for reason in [
        "x",
        "test",
        "ok",
        "because",
        "test test",
        "just a test",
        "Quiet Lantern",
        "a a a",
        "see above",
    ] {
        let repo = repo("The Quiet Lantern.");
        allow(repo.path(), &entry(reason));
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 1, "{reason}: {out}");
        assert!(
            out.contains("ALLOWED_PRIVATE_NAMES_MALFORMED"),
            "{reason}: {out}"
        );
        assert!(out.contains("reason"), "{reason}: {out}");
        assert!(!out.contains("Quiet Lantern"), "{reason}: {out}");
    }
    for reason in [
        "a product",
        "an ordinary word",
        "public since 2024",
        "ein Produkt",
        "\u{516c}\u{958b}\u{88fd}\u{54c1}",
    ] {
        let repo = repo("The Quiet Lantern.");
        allow(repo.path(), &entry(reason));
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 0, "{reason}: {out}");
    }
    let readme =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md")).unwrap();
    let printed = readme
        .lines()
        .find_map(|l| l.strip_prefix("key: "))
        .expect("the README shows a list")
        .to_owned();
    let digits = "0123456789abcdef";
    for known in [
        printed,
        digits.repeat(2),
        digits.to_uppercase().repeat(3),
        "a1b2c3d4".repeat(4),
    ] {
        let repo = repo("The Quiet Lantern.");
        write(
            &repo.path().join(ALLOWED),
            &format!("version: 1\nkey: {known}\nallowed:\n{}", entry("a product")),
        );
        let (code, out) = run(repo.path(), &["gate"]);
        assert_eq!(code, 1, "{known}: {out}");
        assert!(out.contains("openssl rand -hex 32"), "{known}: {out}");
    }
}

/// A finding can quote a page of the vault that is not selected, or a retired
/// one: those names are withheld too, by `validate`, `gate` and `build`.
#[test]
fn names_of_an_unselected_vault_and_of_retired_pages_are_withheld() {
    let repo = repo("x");
    write(
        &repo.path().join("ontology/retired-pages.yaml"),
        "version: 1\nretired:\n  - name: Velvet Anvil\n    vault: knowledge\n    retired: 2026-12-01\n",
    );
    for hidden in ["Dim Harbour", "Dim Harbours", "Velvet Anvil"] {
        // The type is quoted by the finding, which is an error on a public page.
        write(
            &repo.path().join("knowledge/Open Talks.md"),
            &format!(
                "---\ntype: '{hidden}'\npublic: true\nstatus: stable\nresource: urn:ngm:class:open-talks\n---\nx\n"
            ),
        );
        let out = repo.path().join("out");
        for args in [
            &["validate"][..],
            &["validate", "--json"],
            &["gate"],
            &["gate", "--json"],
            &["build", "--out", out.to_str().unwrap()],
        ] {
            let (code, text) = run(repo.path(), args);
            assert_ne!(code, 0, "{hidden} {args:?}: {text}");
            assert!(!text.contains(hidden), "{hidden} {args:?}: {text}");
        }
    }
    // A list that cannot be read: nothing is known, so nothing is quoted.
    write(
        &repo.path().join("ontology/retired-pages.yaml"),
        "version: 9\n",
    );
    for args in [&["validate"][..], &["validate", "--json"]] {
        let (_, text) = run(repo.path(), args);
        assert!(!text.contains("Velvet Anvil"), "{args:?}: {text}");
        assert!(text.contains("cannot be read"), "{args:?}: {text}");
    }
}

/// An address with a public page's slug in it excuses that slug, and not the
/// rest of the text it is in.
#[test]
fn a_public_slug_in_a_file_does_not_hide_a_private_name_beside_it() {
    let repo = repo("x");
    for (title, public) in [("Published Corpus", false), ("Pages", true)] {
        write(
            &repo.path().join(format!("knowledge/{title}.md")),
            &class(title, public, "", "x"),
        );
    }
    let out = repo.path().join("out");
    let (code, text) = run(repo.path(), &["build", "--out", out.to_str().unwrap()]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("PRIVATE_NAME_IN_OUTPUT"), "{text}");
    assert!(text.contains("index.md"), "{text}");
    assert!(!out.exists(), "a refused build wrote a bundle");
}

/// A private page's IRI says which page it is, even where it holds no name.
#[test]
fn the_iri_of_a_private_page_is_withheld_from_messages() {
    let repo = repo("x");
    write(
        &repo.path().join("knowledge/Velvet Anvil.md"),
        &class("Velvet Anvil", false, "", "x").replace("class:velvet-anvil", "class:n7"),
    );
    write(
        &repo.path().join("knowledge/Open Talks.md"),
        "---\ntype: 'urn:ngm:class:n7'\npublic: true\nstatus: stable\nresource: urn:ngm:class:open-talks\n---\nx\n",
    );
    for args in [
        &["validate"][..],
        &["validate", "--json"],
        &["gate"],
        &["gate", "--json"],
    ] {
        let (code, text) = run(repo.path(), args);
        assert_ne!(code, 0, "{args:?}: {text}");
        assert!(!text.contains("class:n7"), "{args:?}: {text}");
    }
}
