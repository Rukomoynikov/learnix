use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use pulldown_cmark::{html, Options, Parser};

use super::model::{ExampleKind, ExampleResultMode, Lesson, LessonAsset, TaskSpec};

/// Loads and validates the whole curriculum from a content directory.
///
/// Lessons live on disk (not in the database) so that they get git history,
/// code review, and CI testing. Each chapter is a directory named `NN-slug`
/// containing `lesson.md` and `task.toml`.
#[derive(Debug, Clone)]
pub struct Curriculum {
    pub lessons: Vec<Lesson>,
}

impl Curriculum {
    /// Loads every chapter under `content_dir`, sorted by numeric prefix, and
    /// validates the result. Returns an error (fail fast at startup) when the
    /// content is malformed so broken exercises never reach learners.
    pub fn load(content_dir: impl AsRef<Path>) -> Result<Curriculum> {
        let content_dir = content_dir.as_ref();
        let mut lessons = Vec::new();

        let mut entries: Vec<PathBuf> = std::fs::read_dir(content_dir)
            .with_context(|| format!("reading content dir {}", content_dir.display()))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();

        for dir in entries {
            let lesson =
                load_lesson(&dir).with_context(|| format!("loading lesson {}", dir.display()))?;
            lessons.push(lesson);
        }

        lessons.sort_by_key(|l| l.order);
        validate(&lessons)?;
        Ok(Curriculum { lessons })
    }

    pub fn get(&self, slug: &str) -> Option<&Lesson> {
        self.lessons.iter().find(|l| l.slug == slug)
    }

    /// Index (0-based) of a lesson by slug.
    pub fn index_of(&self, slug: &str) -> Option<usize> {
        self.lessons.iter().position(|l| l.slug == slug)
    }
}

fn load_lesson(dir: &Path) -> Result<Lesson> {
    let slug = dir
        .file_name()
        .and_then(|s| s.to_str())
        .context("invalid lesson directory name")?
        .to_string();

    let order = slug
        .split('-')
        .next()
        .and_then(|p| p.parse::<u32>().ok())
        .with_context(|| format!("lesson dir '{slug}' must start with a numeric prefix"))?;

    let md_path = dir.join("lesson.md");
    let md = std::fs::read_to_string(&md_path)
        .with_context(|| format!("reading {}", md_path.display()))?;
    let body_html = render_markdown(&md);

    let task_path = dir.join("task.toml");
    let task_raw = std::fs::read_to_string(&task_path)
        .with_context(|| format!("reading {}", task_path.display()))?;
    let task: TaskSpec =
        toml::from_str(&task_raw).with_context(|| format!("parsing {}", task_path.display()))?;

    let assets = load_assets(dir)?;

    Ok(Lesson {
        slug,
        order,
        body_html,
        task,
        assets,
    })
}

/// Loads every file under a lesson directory except the lesson spec files.
fn load_assets(dir: &Path) -> Result<Vec<LessonAsset>> {
    let mut assets = Vec::new();
    collect_assets(dir, dir, &mut assets)?;
    assets.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(assets)
}

fn collect_assets(root: &Path, current: &Path, out: &mut Vec<LessonAsset>) -> Result<()> {
    for entry in std::fs::read_dir(current)
        .with_context(|| format!("reading assets in {}", current.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_assets(root, &path, out)?;
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("invalid asset file name")?;
        if name == "lesson.md" || name == "task.toml" {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .with_context(|| format!("asset path outside lesson dir: {}", path.display()))?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let contents = std::fs::read_to_string(&path)
            .with_context(|| format!("reading asset {}", path.display()))?;
        out.push(LessonAsset {
            path: rel_str,
            contents,
        });
    }
    Ok(())
}

/// Renders GitHub-flavoured-ish markdown to HTML.
pub fn render_markdown(md: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_FOOTNOTES);
    let parser = Parser::new_ext(md, options);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

fn validate(lessons: &[Lesson]) -> Result<()> {
    if lessons.is_empty() {
        bail!("no lessons found in content directory");
    }
    // Unique ids and orders.
    for (i, l) in lessons.iter().enumerate() {
        if l.task.id.trim().is_empty() {
            bail!("lesson '{}' has an empty task id", l.slug);
        }
        if l.task.title.trim().is_empty() {
            bail!("lesson '{}' has an empty title", l.slug);
        }
        validate_examples(l)?;
        for j in (i + 1)..lessons.len() {
            if lessons[i].task.id == lessons[j].task.id {
                bail!(
                    "duplicate task id '{}' in '{}' and '{}'",
                    lessons[i].task.id,
                    lessons[i].slug,
                    lessons[j].slug
                );
            }
            if lessons[i].order == lessons[j].order {
                bail!(
                    "duplicate chapter order {} in '{}' and '{}'",
                    lessons[i].order,
                    lessons[i].slug,
                    lessons[j].slug
                );
            }
        }
    }
    Ok(())
}

fn validate_examples(lesson: &Lesson) -> Result<()> {
    for (index, example) in lesson.task.examples.iter().enumerate() {
        if example.id.trim().is_empty() {
            bail!("lesson '{}' has an example with an empty id", lesson.slug);
        }
        if !example
            .id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        {
            bail!(
                "example id '{}' in lesson '{}' must contain only letters, numbers, '-' or '_'",
                example.id,
                lesson.slug
            );
        }
        if example.title.trim().is_empty() {
            bail!(
                "example '{}' in lesson '{}' has an empty title",
                example.id,
                lesson.slug
            );
        }
        if example.source.trim().is_empty() {
            bail!(
                "example '{}' in lesson '{}' has empty source",
                example.id,
                lesson.slug
            );
        }
        if example.timeout_seconds == Some(0) {
            bail!(
                "example '{}' in lesson '{}' has a zero timeout",
                example.id,
                lesson.slug
            );
        }
        if lesson.task.examples[..index]
            .iter()
            .any(|other| other.id == example.id)
        {
            bail!(
                "duplicate example id '{}' in lesson '{}'",
                example.id,
                lesson.slug
            );
        }

        match (example.kind, example.result) {
            (ExampleKind::NixEval, ExampleResultMode::Value) => {
                if !example.result_path.is_empty() {
                    bail!(
                        "evaluation example '{}' in lesson '{}' cannot have a result_path",
                        example.id,
                        lesson.slug
                    );
                }
            }
            (ExampleKind::NixBuild, ExampleResultMode::File | ExampleResultMode::Run) => {
                if !is_safe_example_path(&example.result_path) {
                    bail!(
                        "build example '{}' in lesson '{}' has an unsafe result_path",
                        example.id,
                        lesson.slug
                    );
                }
            }
            _ => {
                bail!(
                    "example '{}' in lesson '{}' has an incompatible type and result mode",
                    example.id,
                    lesson.slug
                );
            }
        }
    }
    Ok(())
}

fn is_safe_example_path(raw: &str) -> bool {
    if raw.is_empty() {
        return false;
    }
    let path = Path::new(raw);
    !path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_markdown_headings() {
        let html = render_markdown("# Title\n\nsome **bold** text");
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
    }

    #[test]
    fn loads_and_validates_a_lesson_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("01-intro");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("lesson.md"), "# Hello\n").unwrap();
        std::fs::write(
            dir.join("task.toml"),
            r#"
id = "intro-01"
title = "Intro"
type = "nix_eval"
instructions = "do it"
starter = "42"
timeout_seconds = 5
[[tests]]
name = "value"
expected = "42"
"#,
        )
        .unwrap();

        let cur = Curriculum::load(tmp.path()).unwrap();
        assert_eq!(cur.lessons.len(), 1);
        let l = &cur.lessons[0];
        assert_eq!(l.slug, "01-intro");
        assert_eq!(l.order, 1);
        assert_eq!(l.task.id, "intro-01");
        assert_eq!(l.task.tests.len(), 1);
        assert!(l.task.hints.is_empty());
        assert!(l.body_html.contains("<h1>Hello</h1>"));
        assert!(l.assets.is_empty());
    }

    #[test]
    fn loads_bundled_assets() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("07-package");
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(dir.join("src")).unwrap();
        std::fs::write(dir.join("lesson.md"), "# Package\n").unwrap();
        std::fs::write(dir.join("src/greet.sh"), "#!/bin/sh\necho hi\n").unwrap();
        std::fs::write(
            dir.join("task.toml"),
            r#"
id = "pkg-01"
title = "Package"
type = "nix_build"
instructions = "do it"
starter = "derivation { }"
timeout_seconds = 60
[[tests]]
name = "builds"
check = "builds"
"#,
        )
        .unwrap();

        let cur = Curriculum::load(tmp.path()).unwrap();
        let assets = &cur.lessons[0].assets;
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].path, "src/greet.sh");
        assert!(assets[0].contents.contains("echo hi"));
    }

    #[test]
    fn rejects_empty_content_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(Curriculum::load(tmp.path()).is_err());
    }

    #[test]
    fn loads_markdown_hints() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("01-hints");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("lesson.md"), "# Hints\n").unwrap();
        std::fs::write(
            dir.join("task.toml"),
            r#"
id = "hints-01"
title = "Hints"
instructions = "do it"
hints = ["Try **binding** the value.", "Use `let ... in`."]
[[tests]]
name = "value"
expected = "42"
"#,
        )
        .unwrap();

        let cur = Curriculum::load(tmp.path()).unwrap();
        assert_eq!(cur.lessons[0].task.hints.len(), 2);
        assert!(cur.lessons[0].task.hints[0].contains("**binding**"));
    }

    fn write_example_lesson(task_extra: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("01-examples");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("lesson.md"), "# Examples\n").unwrap();
        std::fs::write(
            dir.join("task.toml"),
            format!(
                r#"
id = "examples-01"
title = "Examples"
instructions = "do it"
starter = "42"
{task_extra}
[[tests]]
name = "value"
expected = "42"
"#
            ),
        )
        .unwrap();
        tmp
    }

    #[test]
    fn loads_examples_with_kind_specific_timeout_defaults() {
        let tmp = write_example_lesson(
            r#"
[[examples]]
id = "value"
title = "Evaluate"
type = "nix_eval"
source = "1 + 2"

[[examples]]
id = "build"
title = "Build"
type = "nix_build"
source = "derivation {}"
result = "file"
result_path = "."
"#,
        );
        let curriculum = Curriculum::load(tmp.path()).unwrap();
        let examples = &curriculum.lessons[0].task.examples;
        assert_eq!(examples.len(), 2);
        assert_eq!(examples[0].kind, ExampleKind::NixEval);
        assert_eq!(examples[0].timeout_seconds(), 5);
        assert_eq!(examples[1].timeout_seconds(), 120);
    }

    #[test]
    fn rejects_duplicate_example_ids() {
        let tmp = write_example_lesson(
            r#"
[[examples]]
id = "same"
title = "One"
type = "nix_eval"
source = "1"

[[examples]]
id = "same"
title = "Two"
type = "nix_eval"
source = "2"
"#,
        );
        let error = Curriculum::load(tmp.path()).unwrap_err().to_string();
        assert!(error.contains("duplicate example id 'same'"));
    }

    #[test]
    fn rejects_incompatible_result_modes_and_unsafe_paths() {
        let invalid_specs = [
            (
                r#"
[[examples]]
id = "eval-file"
title = "Bad mode"
type = "nix_eval"
source = "1"
result = "file"
result_path = "."
"#,
                "incompatible type and result mode",
            ),
            (
                r#"
[[examples]]
id = "traversal"
title = "Bad path"
type = "nix_build"
source = "derivation {}"
result = "run"
result_path = "../bin/tool"
"#,
                "unsafe result_path",
            ),
        ];

        for (spec, expected) in invalid_specs {
            let tmp = write_example_lesson(spec);
            let error = Curriculum::load(tmp.path()).unwrap_err().to_string();
            assert!(error.contains(expected), "unexpected error: {error}");
        }
    }
}
