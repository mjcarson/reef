//! The service's ties (C187): the stamps the writer's checkout puts on a page's or a repo doc's
//! sections' `code:` links, kept and read from the store alone
//!
//! - **The service resolves nothing.** The writer's checkout read the items and stamped them, so
//!   a put is checked for its shape alone: a commit's id, a path a page or a repo file can have,
//!   and anchors that are one line each and named once.
//! - **A plan's pages and its repo docs share its partition,** and a project's own pages are kept
//!   under the project, which holds no repo docs of its own.
//! - **A page's ties need the page.** A put naming a page the plan or the project doesn't keep is
//!   refused as not found, while a repo doc, which the service can't see, is taken as named.
//! - **A listing is judged** against the newest commit ingested on the plan's branch, or the
//!   project's own for its pages, each tie whose item changed, went or moved since its stamp
//!   flagged (C188).
//! - **A put may confirm sections,** stamping them anew though their text is unchanged, so a
//!   flagged section said to hold is flagged no more (C188).

use reef_api::{Author, PagesOf, StoredTies, TieHome, TiesPut, TiesStamped, check_page_path};
use reef_model::repo_path;
use std::collections::BTreeSet;
use tracing::instrument;

use super::Service;
use super::judging::TiesAt;
use crate::backend::Backend;
use crate::store::{NoPage, Unkeepable};

/// Refuses a put of ties whose shape no writer's checkout sends
///
/// # Arguments
///
/// * `put` - The put
fn check_put(put: &TiesPut) -> anyhow::Result<()> {
    let refuse = |why: String| Err(Unkeepable(why).into());
    // a commit's full id
    let hex = put
        .commit
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !hex || !matches!(put.commit.len(), 40 | 64) {
        return refuse(format!(
            "`{}` is no commit id: one is 40 or 64 hex digits",
            put.commit
        ));
    }
    // a path a page can have, or a repo file
    match put.home {
        TieHome::Page => check_page_path(&put.path).map_err(Unkeepable)?,
        TieHome::Repo => {
            if repo_path(&put.path) != Some(put.path.as_str()) || put.path.contains(['\n', '#']) {
                return refuse(format!(
                    "`{}` is no repo file's path: name it from the repo's root",
                    put.path
                ));
            }
        }
    }
    // and each section's anchor one line, named once
    let mut anchors = BTreeSet::new();
    for section in &put.sections {
        if section.anchor.contains('\n') {
            return refuse("a section's anchor is one line".to_string());
        }
        if !anchors.insert(section.anchor.as_str()) {
            return refuse(format!(
                "section `#{}` of `{}` is sent twice",
                section.anchor, put.path
            ));
        }
    }
    // and each section confirmed one that is sent
    if let Some(anchor) = put
        .confirm
        .iter()
        .find(|anchor| !anchors.contains(anchor.as_str()))
    {
        return refuse(format!(
            "section `#{anchor}` of `{}` is confirmed but not sent, so it holds no tie to confirm",
            put.path
        ));
    }
    Ok(())
}

impl<B: Backend> Service<B> {
    /// Puts one page's or repo doc's sections' ties: a section whose text is unchanged keeps its
    /// stamp unless the put confirms it, any other sent is stamped anew, and a stored one not
    /// sent is dropped
    ///
    /// # Arguments
    ///
    /// * `of` - The plan whose page or doc it is, or the project whose own page
    /// * `put` - The page's or doc's sections and their ties
    /// * `author` - Who stamped them, from the caller's token
    #[instrument(name = "Service::put_ties", skip_all, err(Debug))]
    pub async fn put_ties(
        &self,
        of: PagesOf<'_>,
        put: TiesPut,
        author: &Author,
    ) -> anyhow::Result<TiesStamped> {
        check_put(&put)?;
        // the plan or the project, and a page's own, which must be kept
        let (project, plan) = match of {
            PagesOf::Plan(plan) => {
                self.docs(plan).await?;
                if put.home == TieHome::Page && self.store.page(plan, &put.path).await?.is_none() {
                    return Err(NoPage(format!(
                        "plan `{plan}` keeps no page `{}`, so its ties can't be stamped",
                        put.path
                    ))
                    .into());
                }
                (plan.project.as_str(), plan.plan.as_str())
            }
            PagesOf::Project(project) => {
                self.project_named(project).await?;
                // a project keeps pages of its own, and no repo docs apart from its plans
                if put.home == TieHome::Repo {
                    return Err(Unkeepable(format!(
                        "a repo doc's ties are a plan's: put them in the plan that follows the \
                         branch, not in project `{project}`"
                    ))
                    .into());
                }
                if self.store.project_page(project, &put.path).await?.is_none() {
                    return Err(NoPage(format!(
                        "project `{project}` keeps no page `{}`, so its ties can't be stamped",
                        put.path
                    ))
                    .into());
                }
                (project, "")
            }
        };
        self.store
            .put_ties(project, plan, put, author.clone())
            .await
    }

    /// The stamped sections of a plan's pages and repo docs, or of a project's own pages, or of
    /// one page or doc, each tie whose item changed, went or moved since its stamp flagged
    /// (C188)
    ///
    /// # Arguments
    ///
    /// * `of` - The plan, or the project
    /// * `path` - The one page's or doc's path, if one is named
    #[instrument(name = "Service::ties", skip_all, err(Debug))]
    pub async fn ties(
        &self,
        of: PagesOf<'_>,
        path: Option<&str>,
    ) -> anyhow::Result<Vec<StoredTies>> {
        // refused if the plan or the project isn't known
        let sections = match of {
            PagesOf::Plan(plan) => {
                self.docs(plan).await?;
                let mut sections = self.store.ties(&plan.project, &plan.plan, path).await?;
                self.flag_sections(TiesAt::Plan(plan), &mut sections).await;
                sections
            }
            PagesOf::Project(project) => {
                self.project_named(project).await?;
                let mut sections = self.store.ties(project, "", path).await?;
                self.flag_sections(TiesAt::Project(project), &mut sections)
                    .await;
                sections
            }
        };
        Ok(sections)
    }
}
