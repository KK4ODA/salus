use salus_link::{Place, Trouble};
use std::path::{Path, PathBuf};

/// Joins a name from the window to a folder. Refuses anything that could lead
/// out of it or that Windows would read in a special way.
pub fn inside(folder: &Path, name: &str) -> Result<PathBuf, Trouble> {
    let mut path = folder.to_path_buf();
    for part in name.split('/') {
        let odd = part.is_empty()
            || part.starts_with(' ')
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || "<>:\"\\|?*".contains(c));
        if odd || part.chars().count() > 200 {
            return Err(Trouble::Denied);
        }
        path.push(part);
    }
    Ok(path)
}

fn is_snapshot(name: &str) -> bool {
    name.starts_with("salus-") && name.ends_with(".salusbackup") && !name.contains('/')
}

/// Whether Salus may write, rename or remove this in that place.
pub fn may_write(place: Place, name: &str) -> bool {
    match place {
        Place::Backup | Place::Drive => is_snapshot(name),
        Place::Vault => name.starts_with("Salus/"),
        Place::Export => name.starts_with("Salus export "),
        Place::Import | Place::VaultProgram => false,
    }
}

pub fn may_read(place: Place, name: &str) -> bool {
    match place {
        // Not into folders below the chosen one.
        Place::Import => !name.contains('/'),
        _ => may_write(place, name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_inside() {
        let folder = Path::new("/x");
        for bad in [
            "", "..", "a/../b", "/etc", "a//b", "C:\\a", "C:a", "a\\b", "a.", "a ", ".", "con\0",
            "a:stream",
        ] {
            assert_eq!(inside(folder, bad), Err(Trouble::Denied), "{bad:?}");
        }
        assert_eq!(
            inside(folder, "Salus/2026/a b (1).pdf"),
            Ok("/x/Salus/2026/a b (1).pdf".into())
        );
    }
}
