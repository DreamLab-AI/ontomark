//! A private page's name in public text blocks the gate unless the corpus
//! allows that exact name, and nothing says the name except a local terminal.
//! Every page name here is invented.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ALLOWED: &str = "ontology/allowed-private-names.yaml";
/// The environment variables CI services set.
const CI_VARIABLES: [&str; 3] = ["CI", "GITHUB_ACTIONS", "BUILD_NUMBER"];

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

fn allow(repo: &Path, entries: &str) {
    write(
        &repo.join(ALLOWED),
        &format!("version: 1\nallowed:\n{entries}"),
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
        "  - { name: Quiet Lantern, reason: a public product, date: 2026-12-22 }\n",
    );
    let (code, out) = run(repo.path(), &["gate"]);
    assert_eq!(code, 1, "the other name still blocks: {out}");
    allow(
        repo.path(),
        "  - { name: Quiet Lantern, reason: a public product, date: 2026-12-22 }\n  - { name: Dim Harbour, reason: a place, date: 2026-12-22 }\n",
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
        "  - { name: quiet lantern, reason: other case, date: 2026-12-22 }\n  - { name: Dim Harbour, reason: a place, date: 2026-12-22 }\n",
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
        "  - { name: Quiet Lantern, date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, reason: ' ', date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, reason: ok }\n",
        "  - { name: Quiet Lantern, reason: ok, date: soon }\n",
        "  - { name: Quiet Lantern, reason: ok, date: 2026-13-41 }\n",
        "  - { name: ' ', reason: ok, date: 2026-12-22 }\n",
        "  - { name: Quiet Lantern, reason: ok, date: 2026-12-22, by: x }\n",
        "  - { name: Quiet Lantern, reason: ok, date: 2026-12-22 }\n  - { name: Quiet Lantern, reason: ok, date: 2026-12-22 }\n",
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
    let first = &list[..list.find("  - { name: Hidden").unwrap()];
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
    // Without the list only a local preview builds, and it differs in its
    // markers alone.
    std::fs::remove_file(repo.join(ALLOWED)).unwrap();
    for (out, scope, with) in published {
        std::fs::remove_dir_all(dir.path().join(out)).unwrap();
        let (without, _) = build(out, scope, &[PREVIEW]);
        assert_eq!(with.len(), without.len());
        for ((path, a), (_, b)) in with.iter().zip(&without) {
            let marker = path.ends_with(".generation.json");
            assert_eq!(a == b, !marker, "{out}: {}", path.display());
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
    for extra in [
        &[][..],
        &["--vault", "all"],
        &["--no-redact-private-links"],
        &["--scope", "machine"],
    ] {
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
        "  - { name: Quiet Lantern, reason: a product, date: 2026-12-22 }\n  - { name: Dim Harbour, reason: a place, date: 2026-12-22 }\n",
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

/// The preview flag builds, says so, and marks both markers; it is refused in
/// CI, and with `--publish-out`, whose tree has no marker of its own.
#[test]
fn a_local_preview_is_marked_as_not_publishable() {
    let repo = repo("The Quiet Lantern.");
    let out = repo.path().join("out");
    let args = ["build", PREVIEW, "--out", out.to_str().unwrap()];
    let locally = |args: &[&str]| {
        let mut c = command(repo.path(), args);
        for v in CI_VARIABLES {
            c.env_remove(v);
        }
        said(&c.output().unwrap())
    };
    let (code, text) = locally(&args);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("NOT PUBLISHABLE"), "{text}");
    assert!(!text.contains("Quiet Lantern"), "{text}");
    for marker in [".generation.json", "data/.generation.json"] {
        let marker = std::fs::read_to_string(out.join(marker)).unwrap();
        assert!(marker.contains("\"publishable\": false"), "{marker}");
    }
    std::fs::remove_dir_all(&out).unwrap();
    let staged = repo.path().join("staged");
    let (code, text) = locally(&[&args[..], &["--publish-out", staged.to_str().unwrap()]].concat());
    assert_ne!(code, 0, "{text}");
    for v in CI_VARIABLES {
        let mut c = command(repo.path(), &args);
        let (code, text) = said(&c.env(v, "true").output().unwrap());
        assert_ne!(code, 0, "{v}: {text}");
        assert!(text.contains("PREVIEW_REFUSED"), "{v}: {text}");
    }
    assert!(!out.exists() && !staged.exists());
}
