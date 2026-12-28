use std::{
    collections::HashSet,
    fs::{self, Metadata},
    io,
    path::Path,
};

pub fn folder_size(folder: &Path) -> io::Result<u64> {
    let mut total = 0;
    let mut hard_links = HashSet::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(folder) = pending.pop() {
        let Some(entries) = existing(fs::read_dir(folder))? else {
            continue;
        };
        for entry in entries {
            let entry = entry?;
            let Some(metadata) = existing(entry.metadata())? else {
                continue;
            };
            if metadata.is_dir() {
                pending.push(entry.path());
            }
            if is_first_link(&metadata, &mut hard_links) {
                total += disk_use(&metadata);
            }
        }
    }
    Ok(total)
}

pub fn available_space(path: &Path) -> io::Result<u64> {
    let existing = path
        .ancestors()
        .find(|ancestor| ancestor.exists())
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    fs4::available_space(existing)
}

fn existing<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(unix)]
fn disk_use(metadata: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::blocks(metadata) * 512
}

#[cfg(not(unix))]
fn disk_use(metadata: &Metadata) -> u64 {
    metadata.len()
}

#[cfg(unix)]
fn is_first_link(metadata: &Metadata, seen: &mut HashSet<(u64, u64)>) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.is_dir() || metadata.nlink() == 1 || seen.insert((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn is_first_link(_metadata: &Metadata, _seen: &mut HashSet<(u64, u64)>) -> bool {
    true
}
