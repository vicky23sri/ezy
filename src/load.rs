//! Reads a `.framly` file and every file it brings in with `use "path"`.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::ast::App;
use crate::error::Error;

const MAX_FILES: usize = 200;

pub struct Compiled {
    /// The JavaScript, or a message naming the file, line and column.
    pub result: Result<String, String>,
    /// The first screen as HTML, when it compiled.
    pub page: Option<crate::prerender::Prerendered>,
    /// Changes whenever any file that was read changes.
    pub version: u64,
}

#[derive(Default)]
struct Loader {
    /// Paths as written, indexed by `Pos::file`.
    files: Vec<PathBuf>,
    seen: HashSet<PathBuf>,
    hasher: DefaultHasher,
}

pub fn compile_file(file: &Path) -> Compiled {
    let mut loader = Loader::default();
    let result = loader.load(file.to_path_buf()).and_then(|app| {
        let app = app.ok_or_else(|| format!("cannot read {}", file.display()))?;
        if !app.has_view {
            return Err(format!("{}: the file has no `view {{ ... }}`", file.display()));
        }
        crate::compile_app(app).map_err(|e| loader.describe(&e))
    });
    let (result, page) = match result {
        Ok((js, page)) => (Ok(js), Some(page)),
        Err(message) => (Err(message), None),
    };
    Compiled { result, page, version: loader.hasher.finish() }
}

impl Loader {
    fn describe(&self, error: &Error) -> String {
        let file = self.files.get(error.pos.file).map(|f| f.display().to_string()).unwrap_or_default();
        format!("{file}: {error}")
    }

    /// `None` if this file was already read, which also stops two files that use each other.
    fn load(&mut self, path: PathBuf) -> Result<Option<App>, String> {
        path.hash(&mut self.hasher);
        let cannot = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
        if !self.seen.insert(path.canonicalize().map_err(cannot)?) {
            return Ok(None);
        }
        if self.files.len() == MAX_FILES {
            return Err("too many files".into());
        }
        let source = std::fs::read_to_string(&path).map_err(cannot)?;
        source.hash(&mut self.hasher);
        let index = self.files.len();
        self.files.push(path.clone());

        let tokens = crate::lexer::lex_file(&source, index).map_err(|e| self.describe(&e))?;
        let mut app = crate::parser::parse(tokens).map_err(|e| self.describe(&e))?;
        // Your JavaScript sits in `public/` beside the main file, and saving it reloads too.
        let public = self.files[0].parent().unwrap_or(Path::new("")).join("public");
        for (name, pos) in &app.scripts {
            let target = public.join(name);
            target.hash(&mut self.hasher);
            let Ok(code) = std::fs::read(&target) else {
                return Err(self.describe(&Error::new(*pos, format!("there is no file {}", target.display()))));
            };
            code.hash(&mut self.hasher);
        }
        let mut all = App::default();
        for (name, pos) in std::mem::take(&mut app.uses) {
            let fail = |message: String| self.describe(&Error::new(pos, message));
            if !name.ends_with(".framly") {
                return Err(fail("`use` takes a `.framly` file".into()));
            }
            // Relative to the file that asks for it.
            let target = path.parent().unwrap_or(Path::new("")).join(&name);
            if !target.is_file() {
                let message = fail(format!("there is no file {}", target.display()));
                // So that creating the file later counts as a change.
                target.hash(&mut self.hasher);
                return Err(message);
            }
            if let Some(used) = self.load(target)? {
                if used.has_view || !used.states.is_empty() || !used.timers.is_empty() {
                    return Err(self.describe(&Error::new(pos, format!("`{name}` is used as a part, so it cannot have `state`, `view`, `page`, `load`, `post`, `every` or `after` of its own"))));
                }
                all.append(used);
            }
        }
        all.append(app);
        Ok(Some(all))
    }
}
