//! A repo's code at one commit, as X12 reads it: each Rust file reef's ingest reads, with reef's
//! own facts (C192) and the value walk's beside them, lined up fn for fn, and every call site
//! resolved as an ingest resolves it (`edges::sites`)
//!
//! A binding is what a read names: a local reef's facts keep, with its scope, or a fn's `self`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use reef::git::Checkout;
use reef::outline::EdgeInputs;
use reef::outline::rust::edges::sites;
use reef::outline::rust::facts::Facts;
use reef_api::outline::ItemKind;
use serde::{Deserialize, Serialize};

use crate::values::{self, FileValues};

/// A binding a read can name
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Binding {
    /// A local of reef's facts, by its file and its index among the file's locals
    Local(u32, u32),
    /// A fn's `self`, by its file and its index among the file's fns
    SelfOf(u32, u32),
}

impl Binding {
    /// The file it is in
    pub fn file(self) -> u32 {
        match self {
            Binding::Local(file, _) | Binding::SelfOf(file, _) => file,
        }
    }
}

/// One Rust file of the commit
pub struct Source {
    /// Its path from the repo's root
    pub path: String,
    /// Its text
    pub text: String,
    /// reef's facts for it
    pub facts: Facts,
    /// The value walk's facts for it
    pub values: FileValues,
    /// Each of its fns' index among reef's facts' items, in order
    pub fn_facts: Vec<u32>,
    /// Whether its fns line up with reef's, name for name
    pub aligned: bool,
    /// Its locals' indexes by their names
    pub locals_by_name: HashMap<String, Vec<u32>>,
    /// Its calls' indexes by their names' line and column
    pub call_at: HashMap<(u32, u32), u32>,
}

impl Source {
    /// The innermost fn whose body holds a byte, by its index among the file's fns
    ///
    /// # Arguments
    ///
    /// * `byte` - The byte
    pub fn fn_at(&self, byte: u32) -> Option<u32> {
        // the fn with the latest body start that still holds the byte
        self.values
            .fns
            .iter()
            .enumerate()
            .filter_map(|(at, one)| one.body.map(|body| (at, body)))
            .filter(|(_, (start, end))| *start <= byte && byte < *end)
            .max_by_key(|(_, (start, _))| *start)
            .map(|(at, _)| at as u32)
    }

    /// A line of its text, 0-based, or empty past its end
    ///
    /// # Arguments
    ///
    /// * `line` - The line
    pub fn line(&self, line: u32) -> &str {
        self.text.lines().nth(line as usize).unwrap_or("")
    }
}

/// A repo's code at one commit
pub struct Repo {
    /// The repo's name
    pub name: String,
    /// The commit
    pub commit: String,
    /// Its Rust files the ingest reads
    pub sources: Vec<Source>,
    /// How many of them didn't parse
    pub unread: usize,
    /// Each call site's fns, each by its file's path and its name there, by its site's path,
    /// line and column
    pub sites: HashMap<(String, u32, u32), Vec<(String, String)>>,
    /// Each fn of a lined-up file by its link's path and name, as `(file, fn)`
    pub fn_by_link: HashMap<(String, String), (u32, u32)>,
    /// Each lined-up fn's link, by `(file, fn)`
    pub link_of: HashMap<(u32, u32), String>,
    /// The own names of every fn of the repo
    pub fn_names: HashSet<String>,
}

impl Repo {
    /// Reads a repo's code at a commit
    ///
    /// # Arguments
    ///
    /// * `name` - The repo's name
    /// * `repo` - Its checkout's root
    /// * `rev` - The commit, as a revision the checkout resolves
    pub fn load(name: &str, repo: &Path, rev: &str) -> anyhow::Result<Repo> {
        // the commit, its tree and the files the ingest reads, as X11's corpus reads them
        let checkout = Checkout::open(repo)?;
        let commit = checkout
            .commit(rev)?
            .ok_or_else(|| anyhow::anyhow!("{rev} names no commit in {}", repo.display()))?;
        let tree: BTreeMap<String, String> = checkout.files_at(&commit)?.into_iter().collect();
        let files = reef::code::code_files(&checkout, &tree);
        let parents = checkout.parents(&commit)?;
        // each Rust file's facts, reef's and the value walk's
        let mut sources = Vec::new();
        let mut unread = 0;
        for file in files.iter().filter(|file| file.path.ends_with(".rs")) {
            let Some(text) = checkout
                .blob(&file.blob)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
            else {
                unread += 1;
                continue;
            };
            let (Some(facts), Some(found)) = (reef::outline::rust::facts_of(&text), values::read(&text))
            else {
                unread += 1;
                continue;
            };
            sources.push(Source::new(file.path.clone(), text, facts, found));
        }
        // every call site, resolved as an ingest resolves it
        let mut read = |blob: &str| checkout.blob(blob).ok();
        let found = sites(EdgeInputs {
            commit: &commit,
            parents: &parents,
            files: &files,
            tree: &tree,
            read: &mut read,
        });
        let sites = found
            .into_iter()
            .map(|site| ((site.path, site.line, site.col), site.targets))
            .collect();
        // each lined-up fn by its link, and every fn's own name
        let mut fn_by_link = HashMap::new();
        let mut link_of = HashMap::new();
        let mut fn_names = HashSet::new();
        for (file, source) in sources.iter().enumerate() {
            for one in &source.values.fns {
                fn_names.insert(one.name.clone());
            }
            if !source.aligned {
                continue;
            }
            for (at, fact) in source.fn_facts.iter().enumerate() {
                // a fn declared in a body lands on the item around it, so it has no link
                let Some(code) = source.facts.items[*fact as usize].code else {
                    continue;
                };
                let Some(item) = source.facts.names.get(code as usize) else {
                    continue;
                };
                let key = (file as u32, at as u32);
                fn_by_link.insert((source.path.clone(), item.clone()), key);
                link_of.insert(key, format!("{}::{item}", source.path));
            }
        }
        Ok(Repo {
            name: name.to_string(),
            commit,
            sources,
            unread,
            sites,
            fn_by_link,
            link_of,
            fn_names,
        })
    }

    /// The binding a name read at a byte of a file names: the innermost local of that name in
    /// scope there, or the innermost fn's `self`
    ///
    /// # Arguments
    ///
    /// * `file` - The file
    /// * `name` - The name read
    /// * `byte` - Where it is read
    pub fn binding_at(&self, file: u32, name: &str, byte: u32) -> Option<Binding> {
        let source = &self.sources[file as usize];
        // `self` is the innermost fn's, if it takes one
        if name == "self" {
            let func = source.fn_at(byte)?;
            let takes = source.values.fns[func as usize]
                .params
                .first()
                .is_some_and(|param| param.is_self);
            return takes.then_some(Binding::SelfOf(file, func));
        }
        // the local of that name whose scope holds the byte and starts last
        source
            .locals_by_name
            .get(name)?
            .iter()
            .filter(|at| {
                let local = &source.facts.locals[**at as usize];
                local.start <= byte && byte < local.end
            })
            .max_by_key(|at| source.facts.locals[**at as usize].start)
            .map(|at| Binding::Local(file, *at))
    }

    /// A binding's name
    ///
    /// # Arguments
    ///
    /// * `binding` - The binding
    pub fn name_of(&self, binding: Binding) -> String {
        match binding {
            Binding::Local(file, at) => self.sources[file as usize].facts.locals[at as usize]
                .name
                .clone(),
            Binding::SelfOf(..) => "self".to_string(),
        }
    }

    /// The first byte a binding is in scope at
    ///
    /// # Arguments
    ///
    /// * `binding` - The binding
    pub fn scope_start(&self, binding: Binding) -> u32 {
        match binding {
            Binding::Local(file, at) => self.sources[file as usize].facts.locals[at as usize].start,
            Binding::SelfOf(file, func) => self.sources[file as usize].values.fns[func as usize]
                .body
                .map_or(0, |(start, _)| start),
        }
    }

    /// The 0-based line a binding is bound on
    ///
    /// # Arguments
    ///
    /// * `binding` - The binding
    pub fn bound_line(&self, binding: Binding) -> u32 {
        match binding {
            Binding::Local(file, at) => {
                let source = &self.sources[file as usize];
                let byte = source.facts.locals[at as usize].at as usize;
                source.text[..byte.min(source.text.len())]
                    .bytes()
                    .filter(|byte| *byte == b'\n')
                    .count() as u32
            }
            Binding::SelfOf(file, func) => {
                self.sources[file as usize].values.fns[func as usize].line
            }
        }
    }
}

impl Source {
    /// A file's sources lined up: each of the value walk's fns against reef's `Fn` facts, in
    /// order and by name
    ///
    /// # Arguments
    ///
    /// * `path` - Its path
    /// * `text` - Its text
    /// * `facts` - reef's facts for it
    /// * `values` - The value walk's facts for it
    pub fn new(path: String, text: String, facts: Facts, values: FileValues) -> Source {
        // reef's fns, in the order its walk pushed them
        let fn_facts: Vec<u32> = facts
            .items
            .iter()
            .enumerate()
            .filter(|(_, fact)| fact.kind == ItemKind::Fn)
            .map(|(at, _)| at as u32)
            .collect();
        let aligned = fn_facts.len() == values.fns.len()
            && fn_facts
                .iter()
                .zip(&values.fns)
                .all(|(fact, one)| facts.items[*fact as usize].name == one.name);
        // the lookups a read and a site need
        let mut locals_by_name: HashMap<String, Vec<u32>> = HashMap::new();
        for (at, local) in facts.locals.iter().enumerate() {
            locals_by_name
                .entry(local.name.clone())
                .or_default()
                .push(at as u32);
        }
        let call_at = values
            .calls
            .iter()
            .enumerate()
            .map(|(at, call)| ((call.line, call.col), at as u32))
            .collect();
        Source {
            path,
            text,
            facts,
            values,
            fn_facts,
            aligned,
            locals_by_name,
            call_at,
        }
    }
}
