//! reef's attachment commands: a node's screenshots and casts listed, got, put and removed through
//! the JSON API (C133)
//!
//! ```text
//! reef attachment ls <ID>                     # list a node's attachments
//! reef attachment get <ID> <NAME> [-o FILE]   # an attachment's bytes, to FILE or standard output
//! reef attachment put <ID> <FILE> [--name N]  # attach a file, under its file name unless named
//! reef attachment rm <ID> <NAME>              # remove an attachment its node doesn't name
//! ```
//!
//! A node's markdown names one of its attachments as `attach:<name>`, an image of it drawn in
//! place and a cast played there, and a criterion names those that show it met in its
//! `evidence`, which `reef accept --attach` puts and names in one go.
//!
//! - **A file is checked before it is sent.** Its name must say a kind its bytes are, a PNG, a
//!   JPEG or an asciicast, and it may hold at most 8 MiB, as the service checks again.
//! - **A put of a name the node has replaces it.** Its old bytes are gone once the new ones land.
//! - **A removal is refused while the node names it,** so no link is left leading nowhere.

use reef_api::{Attachment, AttachmentKind, Detached};
use reef_model::{PlanName, check_attachment};
use std::io::Write;
use std::path::Path;

use crate::client::Client;

/// A file to attach, read and checked: its name, its kind and its bytes
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    /// The name it is attached under
    pub name: String,
    /// What its bytes are
    pub kind: AttachmentKind,
    /// Its bytes
    pub bytes: Vec<u8>,
}

impl Upload {
    /// Reads a file to attach, named by its file name unless another is given, and checks that
    /// the name says a kind its bytes are and that it fits
    ///
    /// # Arguments
    ///
    /// * `cwd` - The directory a relative path is read from
    /// * `file` - The file's path
    /// * `name` - The name to attach it under, else its file name
    pub fn read(cwd: &Path, file: &Path, name: Option<&str>) -> anyhow::Result<Upload> {
        let path = cwd.join(file);
        // its name, as given or as the file is called
        let name = match name {
            Some(name) => name.to_string(),
            None => path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .ok_or_else(|| anyhow::anyhow!("{} names no file", file.display()))?,
        };
        // its bytes, whole
        let bytes = std::fs::read(&path)
            .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
        // which must be the kind the name says, and fit
        let kind = check_attachment(&name, &bytes)?;
        Ok(Upload { name, kind, bytes })
    }

    /// The markdown that draws it in its node's text: an image, which a cast plays in place
    pub fn markdown(&self) -> String {
        format!("![{}](attach:{})", self.name, self.name)
    }
}

/// Lists a node's attachments by name, each with its kind and size
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan the node is in
/// * `id` - The node's id
/// * `out` - Where to print them
pub async fn ls<W: Write>(
    client: &Client,
    plan: &PlanName,
    id: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    let listing = client.attachments(plan, id).await?;
    if listing.attachments.is_empty() {
        writeln!(out, "`{id}` has no attachments")?;
        return Ok(());
    }
    for attachment in &listing.attachments {
        writeln!(out, "{}", line(attachment))?;
    }
    Ok(())
}

/// Writes one of a node's attachments' bytes to a file, or to standard output
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan the node is in
/// * `id` - The node's id
/// * `name` - The attachment's name
/// * `cwd` - The directory a relative output path is written in
/// * `file` - The file to write, or `None` for `out`
/// * `out` - Where the bytes go with no file, or what came of it with one
pub async fn get<W: Write>(
    client: &Client,
    plan: &PlanName,
    id: &str,
    name: &str,
    cwd: &Path,
    file: Option<&Path>,
    out: &mut W,
) -> anyhow::Result<()> {
    let bytes = client.attachment(plan, id, name).await?;
    match file {
        // the bytes as they were put, into the file named
        Some(file) => {
            let path = cwd.join(file);
            std::fs::write(&path, &bytes)
                .map_err(|error| anyhow::anyhow!("writing {}: {error}", path.display()))?;
            writeln!(
                out,
                "wrote `{name}` of `{id}` to {} ({})",
                path.display(),
                size(bytes.len() as u64)
            )?;
        }
        // or to standard output, for a pipe
        None => out.write_all(&bytes)?,
    }
    Ok(())
}

/// Attaches a file to a node, and says the markdown that draws it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan the node is in
/// * `id` - The node's id
/// * `upload` - The file, read and checked
/// * `out` - Where to print what came of it
pub async fn put<W: Write>(
    client: &Client,
    plan: &PlanName,
    id: &str,
    upload: Upload,
    out: &mut W,
) -> anyhow::Result<()> {
    let markdown = upload.markdown();
    let attached = attach(client, plan, id, upload).await?;
    let verb = match attached.replaced {
        true => "replaced",
        false => "attached",
    };
    writeln!(out, "{verb} {}", line(&attached.attachment))?;
    writeln!(
        out,
        "draw it in `{id}`'s text with `{markdown}`, or name it in a criterion's `evidence`"
    )?;
    Ok(())
}

/// Attaches a file to a node, in place of any of its name
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan the node is in
/// * `id` - The node's id
/// * `upload` - The file, read and checked
pub async fn attach(
    client: &Client,
    plan: &PlanName,
    id: &str,
    upload: Upload,
) -> anyhow::Result<reef_api::Attached> {
    client
        .put_attachment(plan, id, &upload.name, upload.kind, upload.bytes)
        .await
}

/// Removes one of a node's attachments, unless the node names it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan the node is in
/// * `id` - The node's id
/// * `name` - The attachment's name
/// * `out` - Where to print what came of it
pub async fn rm<W: Write>(
    client: &Client,
    plan: &PlanName,
    id: &str,
    name: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    match client.remove_attachment(plan, id, name).await? {
        Detached::Removed => {
            writeln!(out, "removed `{name}` from `{id}`")?;
            Ok(())
        }
        // refused, saying what still names it
        Detached::Refused(problems) => {
            let said: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            anyhow::bail!("`{name}` wasn't removed:\n{}", said.join("\n"))
        }
    }
}

/// One attachment as a listing line: its name, kind and size
///
/// # Arguments
///
/// * `attachment` - The attachment
fn line(attachment: &Attachment) -> String {
    format!(
        "{} ({}, {})",
        attachment.name,
        attachment.kind.as_str(),
        size(attachment.size)
    )
}

/// A size as a person reads it: bytes, KiB or MiB
///
/// # Arguments
///
/// * `bytes` - How many bytes
fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
    }
}

#[cfg(test)]
mod tests {
    use super::{Upload, size};

    /// A file is read under its own name unless given one, and refused if its bytes aren't the
    /// kind the name says, before anything is sent
    #[test]
    fn a_file_is_checked_before_it_is_sent() {
        let dir = std::env::temp_dir().join(format!("reef-attachment-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("run.cast"),
            b"{\"version\": 2}\n[0.1, \"o\", \"x\"]\n",
        )
        .unwrap();
        // its own name, and the markdown that draws it
        let upload = Upload::read(&dir, "run.cast".as_ref(), None).unwrap();
        assert_eq!(upload.name, "run.cast");
        assert_eq!(upload.markdown(), "![run.cast](attach:run.cast)");
        // a name that says another kind is refused
        let refused = Upload::read(&dir, "run.cast".as_ref(), Some("run.png")).unwrap_err();
        assert!(refused.to_string().contains("named as a png"), "{refused}");
        let _ = std::fs::remove_dir_all(&dir);
        // and sizes read as a person reads them
        assert_eq!(
            (size(12), size(2048), size(3 << 20)),
            (
                "12 B".to_string(),
                "2.0 KiB".to_string(),
                "3.0 MiB".to_string()
            )
        );
    }
}
