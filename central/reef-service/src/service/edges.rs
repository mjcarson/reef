//! The service's edges (C192): what the CLI's ingest sends of each commit's edges between
//! items, and an item's edges both ways, from the store alone
//!
//! - **The service resolves nothing.** Each file's edges come from the CLI that resolved them
//!   in its own checkout, as each blob's items do.
//! - **A commit's edges are read whole once**, its map and every set it names, into the edges
//!   out of each item and into it, and kept in memory for the newest commit read of each
//!   project, so a run of reads of one commit reads the store once.
//! - **An item is named as `code show` names it:** exactly, else by its plain name, and one
//!   that names several is refused, naming them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use reef_api::code::{
    AddEdgeSets, CommitEdges, CommitEdgesAdded, EdgeEnd, EdgeSetsAdded, EdgesLacking, EdgesLacks,
    ItemEdges, named, plain,
};
use tracing::instrument;

use super::Service;
use crate::backend::Backend;
use crate::store::{NoCode, Unkeepable};

/// One commit's edges, out of each item and into it, by the item's file and name
#[derive(Debug, Default)]
pub(crate) struct Graph {
    /// The resolver's version that found them
    version: u32,
    /// The edges out of each item
    out: HashMap<(String, String), Vec<EdgeEnd>>,
    /// The edges into each item
    into: HashMap<(String, String), Vec<EdgeEnd>>,
}

impl Graph {
    /// The resolver's version that found them (C195)
    pub(super) fn version(&self) -> u32 {
        self.version
    }

    /// Each edge: the file and the item it starts at, and its other end (C194)
    pub(super) fn each(&self) -> impl Iterator<Item = (&str, &str, &EdgeEnd)> {
        self.out.iter().flat_map(|((path, from), ends)| {
            ends.iter()
                .map(move |end| (path.as_str(), from.as_str(), end))
        })
    }

    /// The edges out of an item and into it, each by kind then by the other end (C194)
    ///
    /// # Arguments
    ///
    /// * `path` - The item's file's path from the repo's root
    /// * `name` - The item's name in the file
    pub(super) fn ends(&self, path: &str, name: &str) -> (Vec<EdgeEnd>, Vec<EdgeEnd>) {
        let key = (path.to_string(), name.to_string());
        (
            self.out.get(&key).cloned().unwrap_or_default(),
            self.into.get(&key).cloned().unwrap_or_default(),
        )
    }
}

/// What reading edges keeps in memory between reads: each project's newest commit read, and
/// its graph
#[derive(Debug, Default)]
pub(crate) struct EdgesCache {
    /// Each project's last commit read, and its graph
    graphs: Mutex<HashMap<String, (String, Arc<Graph>)>>,
}

impl EdgesCache {
    /// The graph of a commit, if it was read last for its project
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    fn graph(&self, project: &str, sha: &str) -> Option<Arc<Graph>> {
        let graphs = self.graphs.lock().unwrap_or_else(PoisonError::into_inner);
        match graphs.get(project) {
            Some((kept, graph)) if kept == sha => Some(graph.clone()),
            _ => None,
        }
    }

    /// Keeps a commit's graph, over that of any other commit of its project
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `graph` - Its graph
    fn keep(&self, project: &str, sha: &str, graph: Arc<Graph>) {
        let mut graphs = self.graphs.lock().unwrap_or_else(PoisonError::into_inner);
        graphs.insert(project.to_string(), (sha.to_string(), graph));
    }

    /// Lets go of a project's graph, as a put of a commit's edges may change it
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn forget(&self, project: &str) {
        let mut graphs = self.graphs.lock().unwrap_or_else(PoisonError::into_inner);
        graphs.remove(project);
    }
}

/// An item's path within its crate: its file's module path, then its plain name
///
/// # Arguments
///
/// * `module` - Its file's module path
/// * `name` - Its name in its file
fn crate_path(module: &str, name: &str) -> String {
    // the file's own module is its module path alone
    let plain = plain(name);
    match (module.is_empty(), plain.is_empty()) {
        (_, true) => module.to_string(),
        (true, false) => plain,
        (false, false) => format!("{module}::{plain}"),
    }
}

impl<B: Backend> Service<B> {
    /// Which of a commit's edge sets a project lacks, and whether it keeps the commit's edges
    /// already
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `lacks` - The resolver's version, the commit and its sets' ids
    #[instrument(name = "Service::code_edges_lacks", skip_all, err(Debug))]
    pub async fn code_edges_lacks(
        &self,
        project: &str,
        lacks: &EdgesLacks,
    ) -> anyhow::Result<EdgesLacking> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        self.store.edges_lacking(project, lacks).await
    }

    /// Keeps edge sets of a project's code
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `add` - The resolver's version and the sets
    #[instrument(name = "Service::add_edge_sets", skip_all, err(Debug))]
    pub async fn add_edge_sets(
        &self,
        project: &str,
        add: &AddEdgeSets,
    ) -> anyhow::Result<EdgeSetsAdded> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        let kept = self.store.add_edge_sets(project, add).await?;
        Ok(EdgeSetsAdded { kept })
    }

    /// Keeps a commit's edges, once the commit and every set they name are kept
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `edges` - The resolver's version and each file's set
    #[instrument(name = "Service::put_commit_edges", skip_all, err(Debug))]
    pub async fn put_commit_edges(
        &self,
        project: &str,
        sha: &str,
        edges: &CommitEdges,
    ) -> anyhow::Result<CommitEdgesAdded> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        let added = self.store.add_commit_edges(project, sha, edges).await?;
        // a graph read of this commit before is stale now, and so is its code's index (C194)
        self.edges_cache.forget(project);
        self.code_index_cache.forget(project);
        Ok(added)
    }

    /// A commit's graph: kept in memory if it was read last, else read whole from the store
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `modules` - Each of its files' module paths, by path
    pub(super) async fn graph(
        &self,
        project: &str,
        sha: &str,
        modules: &HashMap<String, String>,
    ) -> anyhow::Result<Arc<Graph>> {
        if let Some(graph) = self.edges_cache.graph(project, sha) {
            return Ok(graph);
        }
        // the commit's map, then every set it names
        let Some(edges) = self.store.commit_edges(project, sha).await? else {
            return Err(NoCode(format!(
                "commit {sha} has no edges kept in project `{project}`: `reef code ingest` in a \
                 checkout of it sends them"
            ))
            .into());
        };
        let ids: Vec<String> = {
            let mut ids: Vec<String> = edges.files.values().cloned().collect();
            ids.sort();
            ids.dedup();
            ids
        };
        let sets: HashMap<String, reef_api::code::EdgeSet> = self
            .store
            .edge_sets(project, &ids, edges.version)
            .await?
            .into_iter()
            .map(|set| (set.id.clone(), set))
            .collect();
        // each file's edges, out of its items and into their ends
        let mut graph = Graph {
            version: edges.version,
            ..Graph::default()
        };
        let module_of = |path: &str| modules.get(path).map(String::as_str).unwrap_or_default();
        for (path, id) in &edges.files {
            let Some(set) = sets.get(id) else {
                continue;
            };
            for edge in &set.edges {
                graph
                    .out
                    .entry((path.clone(), edge.from.clone()))
                    .or_default()
                    .push(EdgeEnd {
                        kind: edge.kind,
                        path: edge.path.clone(),
                        name: edge.to.clone(),
                        crate_path: crate_path(module_of(&edge.path), &edge.to),
                        lines: edge.lines.clone(),
                        sites: edge.sites.clone(),
                    });
                graph
                    .into
                    .entry((edge.path.clone(), edge.to.clone()))
                    .or_default()
                    .push(EdgeEnd {
                        kind: edge.kind,
                        path: path.clone(),
                        name: edge.from.clone(),
                        crate_path: crate_path(module_of(path), &edge.from),
                        lines: edge.lines.clone(),
                        sites: edge.sites.clone(),
                    });
            }
        }
        // each item's ends in order, by kind then by the other end
        for ends in graph.out.values_mut().chain(graph.into.values_mut()) {
            ends.sort();
        }
        let graph = Arc::new(graph);
        self.edges_cache.keep(project, sha, graph.clone());
        Ok(graph)
    }

    /// An item's edges both ways at an ingested commit, or its file's module's
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's full id
    /// * `path` - The item's file's path from the repo's root
    /// * `name` - The item's name in the file, or its plain name, or `None` for the file's module
    #[instrument(name = "Service::item_edges", skip_all, err(Debug))]
    pub async fn item_edges(
        &self,
        project: &str,
        sha: &str,
        path: &str,
        name: Option<&str>,
    ) -> anyhow::Result<ItemEdges> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        // the commit, the file it holds at the path, and that file's items
        let commit = self.store.code_commit(project, sha).await?.ok_or_else(|| {
            NoCode(format!(
                "commit {sha} isn't ingested in project `{project}`"
            ))
        })?;
        let file = commit
            .commit
            .files
            .iter()
            .find(|file| file.path == path)
            .cloned()
            .ok_or_else(|| NoCode(format!("commit {sha} has no file `{path}` a grammar reads")))?;
        let blob = self
            .store
            .code_blob(project, &file.blob, commit.commit.version)
            .await?
            .ok_or_else(|| NoCode(format!("blob {} of `{path}` isn't kept", file.blob)))?;
        // the one item the name finds, the file's own module for none
        let name = name.unwrap_or_default();
        let item = match named(&blob.items, name).as_slice() {
            [item] => (*item).clone(),
            [] => {
                return Err(NoCode(format!("`{path}` at {sha} has no item named `{name}`")).into());
            }
            several => {
                let names: Vec<&str> = several.iter().map(|item| item.name.as_str()).collect();
                return Err(Unkeepable(format!(
                    "`{name}` names {} items of `{path}`: name one of {}",
                    names.len(),
                    names.join(", ")
                ))
                .into());
            }
        };
        // and its edges, from the commit's graph
        let modules: HashMap<String, String> = commit
            .commit
            .files
            .iter()
            .map(|file| (file.path.clone(), file.module.clone()))
            .collect();
        let graph = self.graph(project, sha, &modules).await?;
        let key = (path.to_string(), item.name.clone());
        Ok(ItemEdges {
            commit: sha.to_string(),
            version: graph.version,
            path: item.path(&file.module),
            out: graph.out.get(&key).cloned().unwrap_or_default(),
            into: graph.into.get(&key).cloned().unwrap_or_default(),
            file,
            item,
        })
    }
}
