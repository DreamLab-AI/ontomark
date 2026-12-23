//! Non-public pages at the command line: what the CLI prints about them, and
//! the two commands that handle private names as data.
//! Every page name here is invented.

use std::path::Path;
use std::process::{Command, Output};

const VOCABULARY: &str = r#"version: 1
namespace: "urn:ngm:class:"
types:
  Class: { owl: "owl:Class", required: [resource, status] }
relations:
  is-a: { owl: "rdfs:subClassOf" }
"#;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn class(title: &str, public: bool, extra: &str) -> String {
    format!(
        "---\ntype: Class\ntitle: {title}\npublic: {public}\nstatus: stable\nresource: urn:ngm:class:{}\n{extra}---\nA page.\n",
        title.to_lowercase().replace(' ', "-")
    )
}

/// A knowledge vault with one public page and one private page named
/// `Quiet Lantern`.
fn repo(private_extra: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("ontology/vocabulary.yaml"), VOCABULARY);
    write(
        &dir.path().join("knowledge/Open Harbour.md"),
        &class("Open Harbour", true, ""),
    );
    write(
        &dir.path().join("knowledge/Quiet Lantern.md"),
        &class("Quiet Lantern", false, private_extra),
    );
    dir
}

fn ontomark(repo: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ontomark"))
        .arg("--repo")
        .arg(repo)
        .args(args)
        .output()
        .expect("the ontomark binary runs")
}

/// Private names are shown on a local terminal only: run on a pseudo-terminal
/// (util-linux `script`) without the variables that CI sets.
fn on_a_terminal(repo: &Path, args: &[&str]) -> Output {
    let quoted: Vec<String> = std::iter::once(env!("CARGO_BIN_EXE_ontomark").to_owned())
        .chain(["--repo".to_owned(), repo.display().to_string()])
        .chain(args.iter().map(|a| (*a).to_owned()))
        .map(|a| format!("'{a}'"))
        .collect();
    Command::new("script")
        .args(["-qec", &quoted.join(" "), "/dev/null"])
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .expect("util-linux `script`")
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// An error on a non-public page is reported by code and vault, never by
/// name; `--show-private-names` names it; `--publication` does not fail on
/// it, and neither does the build.
#[test]
fn an_error_on_a_non_public_page_is_reported_without_its_name_and_does_not_stop_publication() {
    // A credential in the body is a validation error (`SECRET_DETECTED`).
    let repo = repo("");
    let page = repo.path().join("knowledge/Quiet Lantern.md");
    let text_now = std::fs::read_to_string(&page).unwrap();
    std::fs::write(
        &page,
        text_now.replace("A page.", "key sk-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
    )
    .unwrap();

    let plain = ontomark(repo.path(), &["validate"]);
    let out = text(&plain);
    assert_ne!(plain.status.code(), Some(0), "{out}");
    assert!(out.contains("(a non-public page) in knowledge"), "{out}");
    assert!(!out.contains("Quiet Lantern"), "{out}");

    let json = ontomark(repo.path(), &["validate", "--json"]);
    assert!(!text(&json).contains("Quiet Lantern"), "{}", text(&json));

    let named = on_a_terminal(repo.path(), &["validate", "--show-private-names"]);
    assert!(text(&named).contains("Quiet Lantern"), "{}", text(&named));

    let publication = ontomark(repo.path(), &["validate", "--publication"]);
    assert_eq!(publication.status.code(), Some(0), "{}", text(&publication));
    let gate = ontomark(repo.path(), &["gate", "--publication"]);
    assert_eq!(gate.status.code(), Some(0), "{}", text(&gate));

    let out_dir = repo.path().join("out");
    let build = ontomark(repo.path(), &["build", "--out", out_dir.to_str().unwrap()]);
    let said = text(&build);
    assert_eq!(build.status.code(), Some(0), "{said}");
    assert!(
        said.contains("non-public pages in knowledge do not stop publication"),
        "{said}"
    );
    assert!(!said.contains("Quiet Lantern"), "{said}");
}

/// A frontmatter that does not parse leaves the page's visibility
/// unknown, so everything stops (fail closed), and the page, which may be
/// private, is named only on request.
#[test]
fn an_unparseable_frontmatter_stops_everything_and_is_named_only_on_request() {
    let repo = repo("");
    write(
        &repo.path().join("knowledge/Quiet Lantern.md"),
        "---\ntitle: [unclosed\npublic: false\n---\nA page.\n",
    );
    for args in [
        &["validate"][..],
        &["validate", "--publication"][..],
        &["build", "--out", "out"][..],
    ] {
        let run = ontomark(repo.path(), args);
        let out = text(&run);
        assert_ne!(run.status.code(), Some(0), "{args:?}: {out}");
        // `validate` says why; `build` stops earlier, at its input census,
        // which prints counts only.
        assert!(
            out.contains("MALFORMED_FRONTMATTER") || out.contains("refused input census"),
            "{args:?}: {out}"
        );
        assert!(!out.contains("Quiet Lantern"), "{args:?}: {out}");
    }
    let named = on_a_terminal(repo.path(), &["validate", "--show-private-names"]);
    assert!(text(&named).contains("Quiet Lantern"), "{}", text(&named));
}

/// A page in a place that is never published cannot become public by having
/// a frontmatter that does not parse, is never closed or is not UTF-8: it is
/// reported by code (which says where) and count, without its name, and stops
/// neither the publication checks nor the build; a link to it by file name,
/// title or alias is still a link to a private page.
#[test]
fn an_unreadable_page_that_is_never_published_does_not_stop_publication() {
    let bad: [(&str, &str, &[u8]); 4] = [
        (
            "knowledge/journals/2031-02-03.md",
            "MALFORMED_JOURNAL",
            b"---\ntitle: Dim Harbour\naliases: [Slow Tide\npublic: true\n---\nx\n",
        ),
        (
            "knowledge/misc/Quiet Tray.md",
            "MALFORMED_HELD_BACK_PAGE",
            b"---\ntitle: Dim Harbour\naliases: [Slow Tide\npublic: true\n---\nx\n",
        ),
        (
            "knowledge/a/_misc/Quiet Tray.md",
            "UNCLOSED_FRONTMATTER",
            b"---\ntitle: Dim Harbour\naliases: [Slow Tide]\npublic: true\n",
        ),
        (
            "knowledge/journals/2031-02-04.md",
            "MALFORMED_JOURNAL",
            b"---\ntitle: Dim Harbour\naliases: [Slow Tide]\npublic: true\n---\n\xff\xfe\n",
        ),
    ];
    for (path, code, bytes) in bad {
        let repo = repo("");
        let file = repo.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, bytes).unwrap();
        let stem = file.file_stem().unwrap().to_str().unwrap().to_owned();
        write(
            &repo.path().join("knowledge/Open Harbour.md"),
            &class("Open Harbour", true, "").replace(
                "A page.",
                &format!("A page. See [[{stem}|a]], [[Dim Harbour|b]] and [[Slow Tide|c]]."),
            ),
        );
        let out_dir = repo.path().join("out");
        let staged = repo.path().join("staged");
        for args in [
            &["validate", "--publication"][..],
            &["gate", "--publication"][..],
            &[
                "build",
                "--out",
                out_dir.to_str().unwrap(),
                "--publish-out",
                staged.to_str().unwrap(),
            ][..],
        ] {
            let run = ontomark(repo.path(), args);
            let out = text(&run);
            assert_eq!(run.status.code(), Some(0), "{path} {args:?}: {out}");
            for name in [stem.as_str(), "Dim Harbour", "Slow Tide"] {
                assert!(!out.contains(name), "{path} {args:?}: {out}");
            }
            if args[0] != "gate" {
                assert!(out.contains(code), "{path} {args:?}: {out}");
            }
        }
        let page = std::fs::read_to_string(staged.join("pages/Open Harbour.md")).unwrap();
        assert!(page.contains("A page. See a, b and c."), "{path}: {page}");
    }
}

/// The same bytes where a page could be published stop everything.
#[test]
fn an_unreadable_page_in_a_publishable_place_stops_the_publication() {
    for (path, bytes) in [
        (
            "knowledge/Quiet Tray.md",
            &b"---\ntitle: [x\npublic: false\n---\nx\n"[..],
        ),
        (
            "knowledge/deep/Quiet Tray.md",
            &b"---\ntitle: x\npublic: false\n"[..],
        ),
        (
            "knowledge/miscellany/Quiet Tray.md",
            &b"---\ntitle: x\n---\n\xff\n"[..],
        ),
    ] {
        let repo = repo("");
        let file = repo.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, bytes).unwrap();
        let staged = repo.path().join("staged");
        let run = ontomark(
            repo.path(),
            &[
                "build",
                "--out",
                repo.path().join("out").to_str().unwrap(),
                "--publish-out",
                staged.to_str().unwrap(),
            ],
        );
        assert_ne!(run.status.code(), Some(0), "{path}: {}", text(&run));
        assert!(!staged.join("pages/Open Harbour.md").exists(), "{path}");
    }
}

/// With the site's origin in the profile, a full address of a private page
/// on the site is a link to it, in the body and as a bare address; the same
/// path on another site, and a public page's address, stay. Without the
/// setting no address is the site's own.
#[test]
fn a_full_address_on_the_sites_own_origin_is_a_reference_once_the_profile_names_the_site() {
    let repo = repo("");
    write(
        &repo.path().join("knowledge/Open Harbour.md"),
        &class("Open Harbour", true, "").replace(
            "A page.",
            "A [one](https://notes.example.org:443/notes/Quiet-Lantern), \
             [two](https://www.notes.example.org./notes/Quiet-Lantern), \
             bare https://notes.example.org/notes/Quiet-Lantern. \
             B [three](https://notes.example.org/notes/Open-Harbour), \
             [four](https://other.example.org/notes/Quiet-Lantern).",
        ),
    );
    // The address on another site names the page too: the corpus allows it.
    write(
        &repo.path().join("ontology/allowed-private-names.yaml"),
        &format!(
            "version: 1\nkey: {}\nallowed:\n  - {{ name: Quiet Lantern, page: 'urn:ngm:class:quiet-lantern', reason: a lamp, date: 2026-12-22 }}\n",
            // Invented, and no pattern, which is refused.
            ["1f83d9ab", "fb41bd6b", "5be0cd19", "137e2179"].concat()
        ),
    );
    let build = |publication: &str, out: &str| {
        let staged = repo.path().join(format!("{out}-staged"));
        let profile = repo.path().join("profile.yaml");
        write(
            &profile,
            &format!("id: harbour\nversion: '1'\n{publication}"),
        );
        let run = ontomark(
            repo.path(),
            &[
                "--profile",
                profile.to_str().unwrap(),
                "build",
                "--out",
                repo.path().join(out).to_str().unwrap(),
                "--publish-out",
                staged.to_str().unwrap(),
            ],
        );
        assert_eq!(run.status.code(), Some(0), "{}", text(&run));
        std::fs::read_to_string(staged.join("pages/Open Harbour.md")).unwrap()
    };
    let kept = "B [three](https://notes.example.org/notes/Open-Harbour), \
                [four](https://other.example.org/notes/Quiet-Lantern).";
    let page = build(
        "publication:\n  site_origins: [\"https://notes.example.org\"]\n",
        "with",
    );
    assert!(
        page.contains(&format!("A one, two, bare (private link). {kept}")),
        "{page}"
    );
    let page = build("", "without");
    assert!(
        page.contains("bare https://notes.example.org/notes/Quiet-Lantern."),
        "{page}"
    );
}

/// The private set goes to a file, never to standard output, and holds
/// the private page's Quartz slugs, names and IRI but no public page's.
#[test]
fn the_private_set_is_written_to_a_file_and_never_printed() {
    let repo = repo("aliases: [Dim Lamp]\n");
    let refused = ontomark(repo.path(), &["private-set", "--out", "-"]);
    assert_ne!(refused.status.code(), Some(0));
    assert!(!text(&refused).contains("Quiet Lantern"));

    let file = repo.path().join("tmp/private-set.json");
    let run = ontomark(
        repo.path(),
        &[
            "private-set",
            "--vault",
            "knowledge",
            "--out",
            file.to_str().unwrap(),
        ],
    );
    let said = text(&run);
    assert_eq!(run.status.code(), Some(0), "{said}");
    assert!(
        !said.contains("Quiet Lantern") && !said.contains("Dim Lamp"),
        "{said}"
    );
    let set: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(set["format"], "ontomark-private-set/1");
    let has = |side: &str, key: &str, value: &str| {
        set[side][key]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(value))
    };
    assert!(has("private", "slugs", "pages/Quiet-Lantern"), "{set}");
    assert!(has("private", "file_slugs", "Quiet-Lantern"), "{set}");
    assert!(has("private", "names", "Dim Lamp"), "{set}");
    assert!(has("private", "name_slugs", "Dim-Lamp"), "{set}");
    assert!(
        has("private", "iris", "urn:ngm:class:quiet-lantern"),
        "{set}"
    );
    assert!(has("public", "slugs", "pages/Open-Harbour"), "{set}");
    assert!(!has("private", "names", "Open Harbour"), "{set}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the private set is readable by its owner only");
    }
}

/// `retired propose` drafts an entry for a non-public page that left the
/// vault and that a public page still links to, and prints counts only.
#[test]
fn retired_propose_drafts_a_deleted_private_page_a_public_page_still_names() {
    let repo = repo("");
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(repo.path())
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.org",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    write(
        &repo.path().join("knowledge/Open Harbour.md"),
        &class("Open Harbour", true, "").replace("A page.", "See [[Quiet Lantern]]."),
    );
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "one"]);
    std::fs::remove_file(repo.path().join("knowledge/Quiet Lantern.md")).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "two"]);

    let draft = repo.path().join("draft.yaml");
    let run = ontomark(
        repo.path(),
        &["retired", "propose", "--out", draft.to_str().unwrap()],
    );
    let said = text(&run);
    assert_eq!(run.status.code(), Some(0), "{said}");
    assert!(said.contains("proposed 1 retired page(s)"), "{said}");
    assert!(!said.contains("Quiet Lantern"), "{said}");
    let yaml = std::fs::read_to_string(&draft).unwrap();
    assert!(yaml.contains("name: Quiet Lantern"), "{yaml}");
    assert!(yaml.contains("urn:ngm:class:quiet-lantern"), "{yaml}");
    // The draft is a valid tombstone list: once committed, the build treats
    // the page as private and the public page's link is removed.
    let list = yaml
        .lines()
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    write(&repo.path().join("ontology/retired-pages.yaml"), &list);
    let out_dir = repo.path().join("out");
    let build = ontomark(repo.path(), &["build", "--out", out_dir.to_str().unwrap()]);
    assert_eq!(build.status.code(), Some(0), "{}", text(&build));
    let staged = std::fs::read_to_string(out_dir.join("publish/pages/Open Harbour.md")).unwrap();
    assert!(staged.contains("See (private link)."), "{staged}");
}
