//! `ontomark private-set` and `ontomark retired propose`:
//! the two commands that handle the corpus's private names as data.
//!
//! Both write PRIVATE DATA to a file and never to standard output: what they
//! print is a path and counts. The private set feeds the post-render check a
//! publishing workflow runs on the real site; the proposal is a draft of the
//! tombstone list (`ontology/retired-pages.yaml`) for a human to review.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command as Process;

use anyhow::{bail, Context as _};
use clap::{Args, Subcommand};

use ontomark_compile::build::redact::PrivateLinks;
use ontomark_compile::build::retired::{Retired, RetiredPage, VERSION};
use ontomark_compile::input::page::{Page, Vault, VaultKind};
use ontomark_compile::input::vocabulary::Vocabulary;
use ontomark_compile::profile::Profile;

/// `ontomark private-set`.
#[derive(Debug, Args)]
pub struct PrivateSetArgs {
    /// Which vaults to read: `knowledge`, `working` or `all` (the build's
    /// `--vault all` reads both, so the default is `all`).
    #[arg(long, default_value = "all", value_parser = crate::VAULT_VALUES)]
    pub vault: String,
    /// Where to write the set. Required: the set is never printed. Put it
    /// where nothing is uploaded or published (a CI runner's temporary
    /// directory).
    #[arg(long)]
    pub out: PathBuf,
}

/// `ontomark retired …`.
#[derive(Debug, Subcommand)]
pub enum RetiredCommand {
    /// Propose tombstone entries for non-public pages that left the corpus
    /// (deleted, or renamed away) in a git history, for a human to review.
    /// Writes a draft list to `--out`; never writes the corpus's own list.
    Propose(ProposeArgs),
}

/// Every `(commit, path)` where a Markdown file under one of the vault
/// `roots` was deleted or renamed away in the history `args` names, newest
/// first.
fn paths_that_left(
    root: &Path,
    roots: &[(VaultKind, String)],
    args: &ProposeArgs,
) -> anyhow::Result<Vec<(String, String)>> {
    let range = match &args.from {
        Some(from) => format!("{from}..{}", args.to),
        None => args.to.clone(),
    };
    let mut cmd = Process::new("git");
    cmd.arg("-C")
        .arg(root)
        .args([
            "-c",
            "core.quotePath=false",
            "log",
            "--format=@@%H",
            "--name-status",
            "-M",
            "--diff-filter=DR",
        ])
        .arg(&range)
        .arg("--");
    for (_, rel) in roots {
        cmd.arg(if rel.is_empty() { "." } else { rel.as_str() });
    }
    let output = cmd.output().context("running git log")?;
    if !output.status.success() {
        bail!(
            "git log over {range} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    // (commit, path that left) in history order, newest first.
    let mut gone: Vec<(String, String)> = Vec::new();
    let mut commit = String::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Some(c) = line.strip_prefix("@@") {
            c.clone_into(&mut commit);
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(status), Some(path)) = (fields.next(), fields.next()) else {
            continue;
        };
        if (status.starts_with('D') || status.starts_with('R'))
            && std::path::Path::new(path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            gone.push((commit.clone(), path.to_owned()));
        }
    }

    Ok(gone)
}

/// `ontomark retired propose`.
#[derive(Debug, Args)]
pub struct ProposeArgs {
    /// The commit to start after. Absent: the whole history up to `--to`.
    #[arg(long)]
    pub from: Option<String>,
    /// The last commit to read.
    #[arg(long, default_value = "HEAD")]
    pub to: String,
    /// Where to write the draft list. Required: it holds private names and is
    /// never printed.
    #[arg(long)]
    pub out: PathBuf,
    /// Also propose retired pages that no current public page references.
    /// By default only a page still named by a public page's wikilink, or
    /// whose IRI a public page still carries, is proposed: those are the
    /// references a tombstone keeps from being published.
    #[arg(long)]
    pub include_unreferenced: bool,
}

/// The lower-cased wikilink targets (before any `#` or `|`) and the full
/// text of every current public page, for the "still referenced" test.
fn public_references(
    vaults: &[Vault],
    vocab: &Vocabulary,
) -> (std::collections::HashSet<String>, String) {
    let link = regex::Regex::new(r"\[\[([^\[\]|#\\]+)").expect("valid expression");
    let mut targets = std::collections::HashSet::new();
    let mut text = String::new();
    for vault in vaults {
        for page in &vault.pages {
            if !ontomark_compile::check::v3::state::is_published_in(page, vault.kind, Some(vocab)) {
                continue;
            }
            for caps in link.captures_iter(&page.source) {
                let target = caps[1].trim().to_lowercase();
                let target = target.rsplit('/').next().unwrap_or(&target).to_owned();
                let target = target.strip_suffix(".md").unwrap_or(&target).to_owned();
                targets.insert(target);
            }
            text.push_str(&page.source);
            text.push('\n');
        }
    }
    (targets, text)
}

/// Write `bytes` to `out`, readable by the owner only where the platform
/// allows it. `-` is refused: private data never goes to standard output.
fn write_private(out: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if out.as_os_str() == "-" {
        bail!("refusing to write private data to standard output; give --out a file");
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(out)
        .with_context(|| format!("opening {}", out.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("writing {}", out.display()))
}

/// `ontomark private-set`.
///
/// # Errors
/// A vault that cannot be loaded, a tombstone list that cannot be read, or
/// the file not being written.
pub fn private_set(
    args: &PrivateSetArgs,
    root: &Path,
    profile: &Profile,
    vocab: &Vocabulary,
) -> anyhow::Result<()> {
    let vaults = crate::load(root, profile, &crate::vault_kinds(&args.vault))?;
    let refs: Vec<&Vault> = vaults.iter().collect();
    let retired = Retired::discover(root)?;
    let links = PrivateLinks::new_with(&refs, Some(vocab))
        .with_profile(profile)
        .with_retired(&retired);
    let set = links.private_set();
    let mut json = serde_json::to_vec_pretty(&set)?;
    json.push(b'\n');
    write_private(&args.out, &json)?;
    eprintln!(
        "ontomark: private set written to {} (private data: never publish, upload or print it)",
        args.out.display()
    );
    Ok(())
}

/// Why a retired page is proposed: which of its fields made it non-public.
fn category(page: &Page, kind: VaultKind, vocab: &Vocabulary) -> &'static str {
    let rel = page.rel_path.to_string_lossy();
    if !ontomark_parse::visibility::publishable_path(
        &rel,
        ontomark_parse::visibility::HELD_BACK_DIRS,
    ) {
        return "held-back folder";
    }
    let public = page.frontmatter.get("public");
    let visibility = page.frontmatter.get("visibility");
    match (public, visibility) {
        (_, Some(v)) if v.as_str() != Some("public") => "visibility not public",
        (Some(serde_norway::Value::Bool(false)), _) => "public: false",
        (None, _) if kind == VaultKind::Working && vocab.is_v3() => "no visibility: public",
        (None, _) => "no public field",
        _ => "public field not true",
    }
}

/// `ontomark retired propose`.
///
/// # Errors
/// `git` failing, a vault that cannot be loaded, or the file not being
/// written.
#[allow(clippy::too_many_lines)] // one pass over the history, in order
pub fn propose(
    args: &ProposeArgs,
    root: &Path,
    profile: &Profile,
    vocab: &Vocabulary,
) -> anyhow::Result<()> {
    let roots: Vec<(VaultKind, String)> = [VaultKind::Knowledge, VaultKind::Working]
        .into_iter()
        .filter_map(|kind| {
            let dir = profile
                .layout
                .root_of(root, kind)
                .ok()
                .filter(|d| d.is_dir())?;
            let rel = dir.strip_prefix(root).ok()?.to_string_lossy().into_owned();
            Some((kind, rel))
        })
        .collect();
    let gone = paths_that_left(root, &roots, args)?;

    let kinds: Vec<VaultKind> = roots.iter().map(|(kind, _)| *kind).collect();
    let current = crate::load(root, profile, &kinds)?;
    let refs: Vec<&Vault> = current.iter().collect();
    let links = PrivateLinks::new_with(&refs, Some(vocab));
    let excluded = profile.layout.excluded_dirs();
    let (targets, public_text) = public_references(&current, vocab);

    let mut proposed: BTreeMap<String, RetiredPage> = BTreeMap::new();
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut count = |key: &'static str| *counts.entry(key).or_default() += 1;
    for (commit, path) in &gone {
        let Some((kind, rel)) = roots.iter().find_map(|(kind, prefix)| {
            let rel = if prefix.is_empty() {
                Some(path.as_str())
            } else {
                path.strip_prefix(prefix.as_str())
                    .and_then(|r| r.strip_prefix('/'))
            };
            rel.map(|r| (*kind, r.to_owned()))
        }) else {
            continue;
        };
        if rel
            .split('/')
            .next()
            .is_some_and(|first| excluded.contains(&first))
        {
            count("skipped: not a page (excluded folder)");
            continue;
        }
        let show = Process::new("git")
            .arg("-C")
            .arg(root)
            .arg("show")
            .arg(format!("{commit}^:{path}"))
            .output()
            .context("running git show")?;
        if !show.status.success() {
            count("skipped: unreadable at the parent commit");
            continue;
        }
        let text = String::from_utf8_lossy(&show.stdout);
        let id = rel.strip_suffix(".md").unwrap_or(&rel).to_owned();
        let Ok(page) = Page::parse(Path::new(path), Path::new(&rel), id.clone(), &text) else {
            count("skipped: frontmatter does not parse");
            continue;
        };
        if ontomark_compile::check::v3::state::is_published_in(&page, kind, Some(vocab)) {
            count("skipped: was public (its name is already published)");
            continue;
        }
        let stem = id.rsplit('/').next().unwrap_or(&id).to_owned();
        if links.is_page_name(kind, &stem) {
            count("skipped: name carried by a current page");
            continue;
        }
        if proposed.contains_key(&stem.to_lowercase()) {
            continue; // newest deletion already proposed
        }
        let mut iris: Vec<String> = ["resource", "page_resource"]
            .iter()
            .filter_map(|k| page.frontmatter.text(k))
            .collect();
        iris.dedup();
        let title = page.frontmatter.text("title").filter(|t| t.trim() != stem);
        let aliases = page.frontmatter.strings("aliases");
        let by_name = std::iter::once(&stem)
            .chain(title.iter())
            .chain(aliases.iter())
            .any(|n| targets.contains(&n.trim().to_lowercase()));
        let by_iri = iris.iter().any(|i| public_text.contains(i.as_str()));
        if !(by_name || by_iri || args.include_unreferenced) {
            count("skipped: no current public page references it");
            continue;
        }
        let entry = RetiredPage {
            name: stem.clone(),
            vault: Some(kind.role_name().to_owned()),
            title,
            aliases,
            iris,
            retired: None,
            note: Some(format!(
                "left the corpus in {}; non-public: {}",
                &commit[..commit.len().min(12)],
                category(&page, kind, vocab)
            )),
        };
        count(category(&page, kind, vocab));
        if !entry.iris.is_empty() {
            count("of which: with an IRI");
        }
        if by_iri {
            count("of which: referenced by IRI");
        }
        count(match kind {
            VaultKind::Knowledge => "of which: knowledge vault",
            VaultKind::Working => "of which: working vault",
        });
        proposed.insert(stem.to_lowercase(), entry);
    }

    let list = Retired {
        version: VERSION,
        retired: proposed.into_values().collect(),
    };
    write_proposal(&list, gone.len(), &counts, &args.out)
}

/// Write the draft list to `out` and print its counts (never a name).
fn write_proposal(
    list: &Retired,
    left: usize,
    counts: &BTreeMap<&'static str, usize>,
    out: &Path,
) -> anyhow::Result<()> {
    let mut yaml = String::from(
        "# DRAFT tombstone list proposed by `ontomark retired propose`: review every\n\
         # entry before copying any into ontology/retired-pages.yaml. PRIVATE DATA:\n\
         # never publish, upload or print this file.\n",
    );
    yaml.push_str(&serde_norway::to_string(list)?);
    write_private(out, yaml.as_bytes())?;
    println!(
        "proposed {} retired page(s) from {} path(s) that left the vaults; draft written to {}",
        list.retired.len(),
        left,
        out.display()
    );
    for (category, n) in counts {
        println!("  {category}: {n}");
    }
    Ok(())
}
